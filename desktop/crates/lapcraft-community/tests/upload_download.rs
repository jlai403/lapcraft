mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use lapcraft_community::{
    AccountProfile, BoardPage, BrowseQuery, ClipDownload, ClipPart, ClipSink, ClipTicket,
    ClipUploadState, ClipUploader, CommunityApi, CommunityError, LapMetadata, PublishedLap,
    download_clip_to_file, upload_clip_file,
};
use lapcraft_formats::LapRecord;

#[derive(Clone, Debug, PartialEq, Eq)]
enum PartCall {
    Part {
        part_number: u32,
        offset: u64,
        bytes: usize,
    },
}

#[derive(Clone, Debug)]
struct DownloadPlan {
    data: Vec<u8>,
    fail_after: Option<usize>,
    honor_range: bool,
}

impl DownloadPlan {
    fn full(data: &[u8]) -> Self {
        Self {
            data: data.to_vec(),
            fail_after: None,
            honor_range: true,
        }
    }

    fn partial(data: &[u8], fail_after: usize) -> Self {
        Self {
            data: data.to_vec(),
            fail_after: Some(fail_after),
            honor_range: true,
        }
    }

    fn ignores_range(data: &[u8]) -> Self {
        Self {
            data: data.to_vec(),
            fail_after: None,
            honor_range: false,
        }
    }
}

struct FakeApi {
    part_bytes: u32,
    refuse_part: Mutex<Option<u32>>,
    begin_calls: Mutex<Vec<u64>>,
    part_calls: Mutex<Vec<PartCall>>,
    completed: Mutex<Option<(String, Vec<ClipPart>, u64)>>,
    download_offsets: Mutex<Vec<u64>>,
    download_plans: Mutex<Vec<DownloadPlan>>,
}

impl FakeApi {
    fn new(part_bytes: u32) -> Self {
        Self {
            part_bytes,
            refuse_part: Mutex::new(None),
            begin_calls: Mutex::new(Vec::new()),
            part_calls: Mutex::new(Vec::new()),
            completed: Mutex::new(None),
            download_offsets: Mutex::new(Vec::new()),
            download_plans: Mutex::new(Vec::new()),
        }
    }

    fn plan_download(&self, plan: DownloadPlan) {
        self.download_plans.lock().unwrap().push(plan);
    }

    fn refuse(&self, part: u32) {
        *self.refuse_part.lock().unwrap() = Some(part);
    }

    fn allow_all_parts(&self) {
        *self.refuse_part.lock().unwrap() = None;
    }

    fn calls(&self) -> Vec<PartCall> {
        self.part_calls.lock().unwrap().clone()
    }
}

impl CommunityApi for FakeApi {
    fn request_code(&self, _email: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn sign_in(&self, _email: &str, _code: &str) -> Result<String, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn sign_out(&self) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn me(&self) -> Result<AccountProfile, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn set_psn(&self, _psn: Option<&str>) -> Result<AccountProfile, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn settings(&self) -> Result<BTreeMap<String, String>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn put_settings(
        &self,
        _values: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn browse(&self, _query: &BrowseQuery) -> Result<BoardPage, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn create_draft(&self, _record: &LapRecord, _server_id: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn upload_telemetry(
        &self,
        _record: &LapRecord,
        _server_id: &str,
        _bytes: &[u8],
    ) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn publish(&self, _server_id: &str) -> Result<PublishedLap, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn fetch_metadata(&self, _server_id: &str) -> Result<LapMetadata, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn fetch_telemetry(&self, _server_id: &str) -> Result<Vec<u8>, CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }

    fn begin_clip(&self, _server_id: &str, bytes: u64) -> Result<ClipTicket, CommunityError> {
        self.begin_calls.lock().unwrap().push(bytes);
        Ok(ClipTicket {
            upload_id: "upload-1".to_owned(),
            part_bytes: self.part_bytes,
            max_bytes: 500 * 1024 * 1024,
        })
    }

    fn put_clip_part(
        &self,
        _server_id: &str,
        _upload_id: &str,
        part_number: u32,
        offset: u64,
        bytes: &[u8],
    ) -> Result<ClipPart, CommunityError> {
        self.part_calls.lock().unwrap().push(PartCall::Part {
            part_number,
            offset,
            bytes: bytes.len(),
        });
        if *self.refuse_part.lock().unwrap() == Some(part_number) {
            return Err(CommunityError::Refused {
                code: "quota_exceeded".to_owned(),
                reason: None,
            });
        }
        Ok(ClipPart {
            part_number,
            etag: format!("etag-{part_number}"),
        })
    }

    fn complete_clip(
        &self,
        _server_id: &str,
        upload_id: &str,
        parts: &[ClipPart],
        bytes: u64,
    ) -> Result<u64, CommunityError> {
        *self.completed.lock().unwrap() = Some((upload_id.to_owned(), parts.to_vec(), bytes));
        Ok(bytes)
    }

    fn download_clip(
        &self,
        _server_id: &str,
        offset: u64,
        sink: &mut dyn ClipSink,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<ClipDownload, CommunityError> {
        self.download_offsets.lock().unwrap().push(offset);
        let plan = self.download_plans.lock().unwrap().remove(0);
        let resumed = offset > 0 && plan.honor_range;
        if offset > 0 && !plan.honor_range {
            sink.reset().map_err(CommunityError::Failed)?;
        }
        let bytes = if resumed && offset as usize <= plan.data.len() {
            &plan.data[offset as usize..]
        } else {
            &plan.data[..]
        };
        let total = plan.data.len() as u64;
        if let Some(fail_after) = plan.fail_after {
            let limit = fail_after.min(bytes.len());
            if limit > 0 {
                sink.write(&bytes[..limit])
                    .map_err(CommunityError::Failed)?;
                on_progress(limit as u64, total);
            }
            return Err(CommunityError::Unavailable("connection lost".to_owned()));
        }
        sink.write(bytes).map_err(CommunityError::Failed)?;
        on_progress(bytes.len() as u64, total);
        Ok(ClipDownload {
            written: bytes.len() as u64,
            total_bytes: Some(total),
            resumed,
        })
    }

    fn unpublish(&self, _server_id: &str) -> Result<(), CommunityError> {
        Err(CommunityError::Failed("not used".to_owned()))
    }
}

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lapcraft-community-{}-{nanos}-{seq}-{name}",
            std::process::id()
        ));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn temp_path(&self) -> PathBuf {
        PathBuf::from(format!("{}.tmp", self.path.display()))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.temp_path());
        let _ = fs::remove_file(PathBuf::from(format!("{}.bak", self.path.display())));
    }
}

#[test]
fn upload_splits_bytes_into_parts_with_offsets_and_reports_progress() {
    let api = FakeApi::new(8);
    let bytes: Vec<u8> = (0..20).collect();
    let mut uploader = ClipUploader::begin(&api, "lap-1", bytes.len() as u64).unwrap();
    let mut progress = Vec::new();
    let result = uploader
        .upload_bytes(&bytes, &mut |sent, total| progress.push((sent, total)))
        .unwrap();
    assert_eq!(result, 20);
    assert_eq!(
        api.calls(),
        vec![
            PartCall::Part {
                part_number: 1,
                offset: 0,
                bytes: 8
            },
            PartCall::Part {
                part_number: 2,
                offset: 8,
                bytes: 8
            },
            PartCall::Part {
                part_number: 3,
                offset: 16,
                bytes: 4
            },
        ]
    );
    assert_eq!(progress, vec![(8, 20), (16, 20), (20, 20)]);
    assert_eq!(uploader.offset(), 20);
    assert_eq!(uploader.parts().len(), 3);
    let completed = api.completed.lock().unwrap().clone().unwrap();
    assert_eq!(completed.0, "upload-1");
    assert_eq!(completed.1.len(), 3);
    assert_eq!(completed.2, 20);
    let state = uploader.state();
    assert_eq!(state.offset, 20);
    assert_eq!(state.total_bytes, 20);
    assert_eq!(state.parts, uploader.parts());
}

#[test]
fn failed_part_records_offset_and_resume_continues_from_it() {
    let api = FakeApi::new(8);
    let bytes: Vec<u8> = (0..20).collect();
    api.refuse(2);
    let mut uploader = ClipUploader::begin(&api, "lap-1", 20).unwrap();
    let error = uploader.upload_bytes(&bytes, &mut |_, _| {}).unwrap_err();
    assert_eq!(error.code(), Some("quota_exceeded"));
    assert!(api.completed.lock().unwrap().is_none());
    let state = uploader.state();
    assert_eq!(state.offset, 8);
    assert_eq!(state.parts.len(), 1);
    assert_eq!(
        api.calls(),
        vec![
            PartCall::Part {
                part_number: 1,
                offset: 0,
                bytes: 8
            },
            PartCall::Part {
                part_number: 2,
                offset: 8,
                bytes: 8
            },
        ]
    );

    api.allow_all_parts();
    let mut resumed = ClipUploader::resume(&api, "lap-1", 20, state).unwrap();
    let mut progress = Vec::new();
    let result = resumed
        .upload_bytes(&bytes, &mut |sent, total| progress.push((sent, total)))
        .unwrap();
    assert_eq!(result, 20);
    assert_eq!(progress, vec![(16, 20), (20, 20)]);
    assert_eq!(
        api.calls(),
        vec![
            PartCall::Part {
                part_number: 1,
                offset: 0,
                bytes: 8
            },
            PartCall::Part {
                part_number: 2,
                offset: 8,
                bytes: 8
            },
            PartCall::Part {
                part_number: 2,
                offset: 8,
                bytes: 8
            },
            PartCall::Part {
                part_number: 3,
                offset: 16,
                bytes: 4
            },
        ]
    );
    let completed = api.completed.lock().unwrap().clone().unwrap();
    assert_eq!(completed.1.len(), 3);
}

#[test]
fn upload_state_rejects_invalid_resume_offsets_and_parts() {
    let api = FakeApi::new(8);
    let base = ClipUploadState {
        upload_id: "upload-1".to_owned(),
        part_bytes: 8,
        max_bytes: 100,
        total_bytes: 20,
        offset: 8,
        parts: vec![ClipPart {
            part_number: 1,
            etag: "etag-1".to_owned(),
        }],
    };
    assert!(ClipUploader::resume(&api, "lap-1", 20, base.clone()).is_ok());
    let mut bad_offset = base.clone();
    bad_offset.offset = 21;
    assert!(ClipUploader::resume(&api, "lap-1", 20, bad_offset).is_err());
    let mut bad_total = base.clone();
    bad_total.total_bytes = 19;
    assert!(ClipUploader::resume(&api, "lap-1", 20, bad_total).is_err());
    let mut bad_parts = base.clone();
    bad_parts.parts = vec![ClipPart {
        part_number: 2,
        etag: "etag-2".to_owned(),
    }];
    assert!(ClipUploader::resume(&api, "lap-1", 20, bad_parts).is_err());
    let mut offset_without_parts = base.clone();
    offset_without_parts.parts.clear();
    assert!(ClipUploader::resume(&api, "lap-1", 20, offset_without_parts).is_err());
    let mut non_boundary_offset = base.clone();
    non_boundary_offset.offset = 10;
    assert!(ClipUploader::resume(&api, "lap-1", 20, non_boundary_offset).is_err());
    let mut offset_zero_with_parts = base.clone();
    offset_zero_with_parts.offset = 0;
    assert!(ClipUploader::resume(&api, "lap-1", 20, offset_zero_with_parts).is_err());
    let mut zero_part_bytes = base.clone();
    zero_part_bytes.part_bytes = 0;
    assert!(ClipUploader::resume(&api, "lap-1", 20, zero_part_bytes).is_err());
    let impossible_count = ClipUploadState {
        upload_id: "upload-1".to_owned(),
        part_bytes: 8,
        max_bytes: 100,
        total_bytes: 20,
        offset: 20,
        parts: vec![
            ClipPart {
                part_number: 1,
                etag: "etag-1".to_owned(),
            },
            ClipPart {
                part_number: 2,
                etag: "etag-2".to_owned(),
            },
            ClipPart {
                part_number: 3,
                etag: "etag-3".to_owned(),
            },
            ClipPart {
                part_number: 4,
                etag: "etag-4".to_owned(),
            },
        ],
    };
    assert!(ClipUploader::resume(&api, "lap-1", 20, impossible_count).is_err());
    let complete = ClipUploadState {
        upload_id: "upload-1".to_owned(),
        part_bytes: 8,
        max_bytes: 100,
        total_bytes: 20,
        offset: 20,
        parts: vec![
            ClipPart {
                part_number: 1,
                etag: "etag-1".to_owned(),
            },
            ClipPart {
                part_number: 2,
                etag: "etag-2".to_owned(),
            },
            ClipPart {
                part_number: 3,
                etag: "etag-3".to_owned(),
            },
        ],
    };
    assert!(ClipUploader::resume(&api, "lap-1", 20, complete).is_ok());
    let empty_start = ClipUploadState {
        upload_id: "upload-1".to_owned(),
        part_bytes: 8,
        max_bytes: 100,
        total_bytes: 20,
        offset: 0,
        parts: Vec::new(),
    };
    assert!(ClipUploader::resume(&api, "lap-1", 20, empty_start).is_ok());
}

#[test]
fn upload_file_reads_from_disk_and_missing_file_is_reported() {
    let file = TempFile::new("replay.mp4");
    fs::write(file.path(), (0..20).collect::<Vec<u8>>()).unwrap();
    let api = FakeApi::new(8);
    let mut progress = Vec::new();
    let (bytes, state) = upload_clip_file(&api, "lap-1", file.path(), None, &mut |sent, total| {
        progress.push((sent, total))
    })
    .unwrap();
    assert_eq!(bytes, 20);
    assert_eq!(state.offset, 20);
    assert_eq!(progress, vec![(8, 20), (16, 20), (20, 20)]);

    let missing = TempFile::new("missing.mp4");
    let failure =
        upload_clip_file(&api, "lap-1", missing.path(), None, &mut |_, _| {}).unwrap_err();
    assert_eq!(
        failure.error,
        CommunityError::Failed("This lap has no replay to upload.".to_owned())
    );
    assert_eq!(failure.state, None);
    assert_eq!(api.begin_calls.lock().unwrap().len(), 1);
}

#[test]
fn upload_clip_file_failure_preserves_partial_state_for_resume() {
    let file = TempFile::new("replay.mp4");
    fs::write(file.path(), (0..20).collect::<Vec<u8>>()).unwrap();
    let api = FakeApi::new(8);
    api.refuse(2);
    let failure = upload_clip_file(&api, "lap-1", file.path(), None, &mut |_, _| {}).unwrap_err();
    assert_eq!(failure.error.code(), Some("quota_exceeded"));
    let state = *failure.state.unwrap();
    assert_eq!(state.offset, 8);
    assert_eq!(state.parts.len(), 1);
    assert!(api.completed.lock().unwrap().is_none());

    api.allow_all_parts();
    let (bytes, completed) =
        upload_clip_file(&api, "lap-1", file.path(), Some(state), &mut |_, _| {}).unwrap();
    assert_eq!(bytes, 20);
    assert_eq!(completed.offset, 20);
    assert_eq!(completed.parts.len(), 3);
    assert_eq!(
        api.calls(),
        vec![
            PartCall::Part {
                part_number: 1,
                offset: 0,
                bytes: 8
            },
            PartCall::Part {
                part_number: 2,
                offset: 8,
                bytes: 8
            },
            PartCall::Part {
                part_number: 2,
                offset: 8,
                bytes: 8
            },
            PartCall::Part {
                part_number: 3,
                offset: 16,
                bytes: 4
            },
        ]
    );
}

#[test]
fn empty_replay_is_reported_before_begin() {
    let api = FakeApi::new(8);
    let file = TempFile::new("empty.mp4");
    fs::write(file.path(), []).unwrap();
    let failure = upload_clip_file(&api, "lap-1", file.path(), None, &mut |_, _| {}).unwrap_err();
    assert_eq!(
        failure.error,
        CommunityError::Failed("This lap has no replay to upload.".to_owned())
    );
    assert_eq!(failure.state, None);
    assert!(api.begin_calls.lock().unwrap().is_empty());
}

#[test]
fn download_writes_temp_then_replaces_target_atomically() {
    let target = TempFile::new("replay.mp4");
    let temp = target.temp_path();
    let api = FakeApi::new(8);
    api.plan_download(DownloadPlan::full(b"clip-bytes"));
    let mut progress = Vec::new();
    let bytes = download_clip_to_file(&api, "lap-1", target.path(), false, &mut |sent, total| {
        progress.push((sent, total));
    })
    .unwrap();
    assert_eq!(bytes, 10);
    assert_eq!(fs::read(target.path()).unwrap(), b"clip-bytes");
    assert!(!temp.exists());
    assert_eq!(*api.download_offsets.lock().unwrap(), vec![0]);
    assert_eq!(progress, vec![(10, 10)]);
}

#[test]
fn interrupted_download_keeps_partial_and_resumes_from_range_offset() {
    let target = TempFile::new("replay.mp4");
    let temp = target.temp_path();
    let api = FakeApi::new(8);
    api.plan_download(DownloadPlan::partial(b"abcdef", 3));
    api.plan_download(DownloadPlan::full(b"abcdef"));
    let error =
        download_clip_to_file(&api, "lap-1", target.path(), true, &mut |_, _| {}).unwrap_err();
    assert!(matches!(error, CommunityError::Unavailable(_)));
    assert!(!target.path().exists());
    assert_eq!(fs::read(&temp).unwrap(), b"abc");

    let mut progress = Vec::new();
    let bytes = download_clip_to_file(&api, "lap-1", target.path(), true, &mut |sent, total| {
        progress.push((sent, total));
    })
    .unwrap();
    assert_eq!(bytes, 6);
    assert_eq!(fs::read(target.path()).unwrap(), b"abcdef");
    assert!(!temp.exists());
    assert_eq!(*api.download_offsets.lock().unwrap(), vec![0, 3]);
    assert_eq!(progress.last(), Some(&(3, 6)));
}

#[test]
fn failed_download_leaves_existing_target_untouched() {
    let target = TempFile::new("replay.mp4");
    fs::write(target.path(), b"old-replay").unwrap();
    let api = FakeApi::new(8);
    api.plan_download(DownloadPlan::partial(b"new-replay", 4));
    let error =
        download_clip_to_file(&api, "lap-1", target.path(), false, &mut |_, _| {}).unwrap_err();
    assert!(matches!(error, CommunityError::Unavailable(_)));
    assert_eq!(fs::read(target.path()).unwrap(), b"old-replay");
}

#[test]
fn download_resets_partial_when_server_ignores_range() {
    let target = TempFile::new("replay.mp4");
    let temp = target.temp_path();
    let api = FakeApi::new(8);
    api.plan_download(DownloadPlan::partial(b"abcdef", 3));
    api.plan_download(DownloadPlan::ignores_range(b"abcdef"));
    let _ = download_clip_to_file(&api, "lap-1", target.path(), true, &mut |_, _| {});
    assert_eq!(fs::read(&temp).unwrap(), b"abc");
    let bytes = download_clip_to_file(&api, "lap-1", target.path(), true, &mut |_, _| {}).unwrap();
    assert_eq!(bytes, 6);
    assert_eq!(fs::read(target.path()).unwrap(), b"abcdef");
    assert_eq!(*api.download_offsets.lock().unwrap(), vec![0, 3]);
}

#[test]
fn download_without_resume_discards_stale_temp_file() {
    let target = TempFile::new("replay.mp4");
    let temp = target.temp_path();
    fs::write(&temp, b"stale").unwrap();
    let api = FakeApi::new(8);
    api.plan_download(DownloadPlan::full(b"fresh"));
    let bytes = download_clip_to_file(&api, "lap-1", target.path(), false, &mut |_, _| {}).unwrap();
    assert_eq!(bytes, 5);
    assert_eq!(fs::read(target.path()).unwrap(), b"fresh");
    assert!(!temp.exists());
    assert_eq!(*api.download_offsets.lock().unwrap(), vec![0]);
}
