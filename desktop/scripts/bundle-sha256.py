#!/usr/bin/env python3
import hashlib
import os
import stat
import sys


def update_path(digest, relative):
    encoded = relative.encode("utf-8")
    digest.update(str(len(encoded)).encode("ascii"))
    digest.update(b"\0")
    digest.update(encoded)


def hash_directory(digest, root, directory):
    entries = sorted(os.listdir(directory), key=os.fsencode)
    count = 0
    total = 0
    for name in entries:
        count += 1
        path = os.path.join(directory, name)
        relative = os.path.relpath(path, root).replace(os.sep, "/")
        info = os.lstat(path)
        if stat.S_ISLNK(info.st_mode):
            digest.update(b"link\0")
            update_path(digest, relative)
            target = os.fsencode(os.readlink(path))
            digest.update(str(len(target)).encode("ascii"))
            digest.update(b"\0")
            digest.update(target)
            total += len(target)
        elif stat.S_ISDIR(info.st_mode):
            digest.update(b"dir\0")
            update_path(digest, relative)
            nested_count, nested_total = hash_directory(digest, root, path)
            count += nested_count
            total += nested_total
        elif stat.S_ISREG(info.st_mode):
            digest.update(b"file\0")
            update_path(digest, relative)
            size = info.st_size
            digest.update(str(size).encode("ascii"))
            digest.update(b"\0")
            read_total = 0
            with open(path, "rb") as handle:
                while True:
                    chunk = handle.read(1024 * 1024)
                    if not chunk:
                        break
                    read_total += len(chunk)
                    total += len(chunk)
                    digest.update(chunk)
            if read_total != size:
                raise RuntimeError(f"file changed while hashing: {path}")
        else:
            raise RuntimeError(f"unsupported bundle entry: {path}")
    return count, total


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: bundle-sha256.py <bundle-dir>")
    root = sys.argv[1]
    if not os.path.isdir(root):
        raise SystemExit(f"not a directory: {root}")
    digest = hashlib.sha256()
    count, _total = hash_directory(digest, root, root)
    if count == 0:
        raise SystemExit(f"empty bundle: {root}")
    print(digest.hexdigest())


if __name__ == "__main__":
    main()
