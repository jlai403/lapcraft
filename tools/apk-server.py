#!/usr/bin/env python3
import argparse
import json
import sys
from email.utils import formatdate
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import quote, unquote, urlsplit

APK_CONTENT_TYPE = "application/vnd.android.package-archive"
CHUNK_SIZE = 64 * 1024


def repo_root():
    return Path(__file__).resolve().parent.parent


def default_apk_path():
    return repo_root() / "android/app/build/outputs/apk/debug/app-debug.apk"


def read_version(apk_path):
    metadata_path = apk_path.with_name("output-metadata.json")
    if not metadata_path.is_file():
        return None
    try:
        data = json.loads(metadata_path.read_text())
        element = data["elements"][0]
        return element.get("versionCode"), element.get("versionName")
    except (OSError, ValueError, KeyError, IndexError, TypeError, AttributeError):
        return None


def etag_for(stat):
    return f'"{stat.st_size}-{stat.st_mtime_ns}"'


def parse_range(header, size):
    if not header:
        return None
    if size <= 0:
        return "invalid"
    if not header.startswith("bytes="):
        return "invalid"
    spec = header[len("bytes="):].strip()
    if "," in spec or "-" not in spec:
        return "invalid"
    start_text, end_text = spec.split("-", 1)
    if start_text == "":
        if not end_text.isdigit():
            return "invalid"
        suffix = int(end_text)
        if suffix <= 0:
            return "invalid"
        return max(size - suffix, 0), size - 1
    if not start_text.isdigit():
        return "invalid"
    start = int(start_text)
    if end_text == "":
        end = size - 1
    else:
        if not end_text.isdigit():
            return "invalid"
        end = int(end_text)
    if start >= size or start > end:
        return "invalid"
    return start, min(end, size - 1)


class ApkServer(ThreadingHTTPServer):
    allow_reuse_address = True
    daemon_threads = True


class ApkHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, format, *args):
        return

    def do_GET(self):
        self.handle_request(head=False)

    def do_HEAD(self):
        self.handle_request(head=True)

    def __getattr__(self, name):
        if name.startswith("do_"):
            return self.method_not_allowed
        raise AttributeError(name)

    def method_not_allowed(self):
        sent = self.send_plain(HTTPStatus.METHOD_NOT_ALLOWED, "Method not allowed", allow="GET, HEAD")
        self.log_result(HTTPStatus.METHOD_NOT_ALLOWED, sent, None)

    def log_result(self, status, sent, range_header):
        status_code = status.value if isinstance(status, HTTPStatus) else status
        sys.stderr.write(
            f"{self.command} {self.path} {status_code} {sent} {range_header or '-'}\n"
        )

    def send_plain(self, status, message, allow=None):
        body = f"{message}\n".encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        if allow:
            self.send_header("Allow", allow)
        self.end_headers()
        if self.command == "HEAD":
            return 0
        self.wfile.write(body)
        return len(body)

    def handle_request(self, head):
        path = unquote(urlsplit(self.path).path)
        if path != f"/{self.server.apk_path.name}":
            sent = self.send_plain(HTTPStatus.NOT_FOUND, "Not found")
            self.log_result(HTTPStatus.NOT_FOUND, sent, None)
            return

        stat = self.server.apk_path.stat()
        range_header = self.headers.get("Range")
        parsed = parse_range(range_header, stat.st_size)
        if parsed == "invalid":
            self.send_response(HTTPStatus.REQUESTED_RANGE_NOT_SATISFIABLE)
            self.send_header("Content-Range", f"bytes */{stat.st_size}")
            self.send_header("Content-Length", "0")
            self.end_headers()
            self.log_result(HTTPStatus.REQUESTED_RANGE_NOT_SATISFIABLE, 0, range_header)
            return

        if parsed is None:
            status = HTTPStatus.OK
            start = 0
            end = stat.st_size - 1
        else:
            status = HTTPStatus.PARTIAL_CONTENT
            start, end = parsed

        length = max(end - start + 1, 0)
        self.send_response(status)
        self.send_header("Content-Type", APK_CONTENT_TYPE)
        self.send_header("Content-Length", str(length))
        self.send_header("Cache-Control", "no-store, must-revalidate")
        self.send_header("ETag", etag_for(stat))
        self.send_header("Last-Modified", formatdate(stat.st_mtime, usegmt=True))
        self.send_header("Accept-Ranges", "bytes")
        if parsed is not None:
            self.send_header("Content-Range", f"bytes {start}-{end}/{stat.st_size}")
        self.end_headers()

        sent = 0
        if not head:
            try:
                with self.server.apk_path.open("rb") as apk_file:
                    apk_file.seek(start)
                    remaining = length
                    while remaining > 0:
                        chunk = apk_file.read(min(CHUNK_SIZE, remaining))
                        if not chunk:
                            break
                        self.wfile.write(chunk)
                        sent += len(chunk)
                        remaining -= len(chunk)
            except (BrokenPipeError, ConnectionResetError):
                pass
        self.log_result(status, sent, range_header)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Serve a local debug APK for device installs.")
    parser.add_argument("--apk", type=Path, default=default_apk_path())
    parser.add_argument("--bind", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=8080)
    args = parser.parse_args(argv)

    apk_path = args.apk.resolve()
    if not apk_path.is_file():
        parser.error(f"APK not found: {apk_path}")

    server = ApkServer((args.bind, args.port), ApkHandler)
    server.apk_path = apk_path

    version = read_version(apk_path)
    version_text = ""
    if version is not None:
        code, name = version
        version_text = f" versionCode={code} versionName={name}"
    host, port = server.server_address[:2]
    print(
        f"Serving {apk_path} ({apk_path.stat().st_size} bytes){version_text} at "
        f"http://{host}:{port}/{quote(apk_path.name)}",
        flush=True,
    )
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
