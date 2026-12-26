use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::api::CommunityApi;
use crate::dto::ClipPart;
use crate::error::CommunityError;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipUploadState {
    pub upload_id: String,
    pub part_bytes: u32,
    pub max_bytes: u64,
    pub total_bytes: u64,
    pub offset: u64,
    pub parts: Vec<ClipPart>,
}

pub struct ClipUploader<'a> {
    api: &'a dyn CommunityApi,
    server_id: String,
    total_bytes: u64,
    upload_id: String,
    part_bytes: u32,
    max_bytes: u64,
    offset: u64,
    parts: Vec<ClipPart>,
}

impl<'a> ClipUploader<'a> {
    pub fn begin(
        api: &'a dyn CommunityApi,
        server_id: &str,
        total_bytes: u64,
    ) -> Result<Self, CommunityError> {
        if total_bytes == 0 {
            return Err(CommunityError::Failed(
                "This lap has no replay to upload.".to_owned(),
            ));
        }
        let ticket = api.begin_clip(server_id, total_bytes)?;
        if ticket.part_bytes == 0 || ticket.upload_id.is_empty() {
            return Err(CommunityError::Failed(
                "The server returned an unreadable upload.".to_owned(),
            ));
        }
        Ok(Self {
            api,
            server_id: server_id.to_owned(),
            total_bytes,
            upload_id: ticket.upload_id,
            part_bytes: ticket.part_bytes,
            max_bytes: ticket.max_bytes,
            offset: 0,
            parts: Vec::new(),
        })
    }

    pub fn resume(
        api: &'a dyn CommunityApi,
        server_id: &str,
        total_bytes: u64,
        state: ClipUploadState,
    ) -> Result<Self, CommunityError> {
        let invalid =
            || CommunityError::Failed("The replay upload could not be resumed.".to_owned());
        if total_bytes == 0
            || state.total_bytes != total_bytes
            || state.upload_id.is_empty()
            || state.part_bytes == 0
            || state.offset > total_bytes
        {
            return Err(invalid());
        }
        for (index, part) in state.parts.iter().enumerate() {
            if part.part_number as usize != index + 1 {
                return Err(invalid());
            }
        }
        let part_bytes = u64::from(state.part_bytes);
        let expected_parts = total_bytes.div_ceil(part_bytes);
        if expected_parts > u64::from(u32::MAX) {
            return Err(invalid());
        }
        let part_count = u64::try_from(state.parts.len()).map_err(|_| invalid())?;
        if part_count > expected_parts {
            return Err(invalid());
        }
        if state.offset == 0 && !state.parts.is_empty() {
            return Err(invalid());
        }
        let expected_offset = part_count.saturating_mul(part_bytes).min(total_bytes);
        if state.offset != expected_offset {
            return Err(invalid());
        }
        Ok(Self {
            api,
            server_id: server_id.to_owned(),
            total_bytes,
            upload_id: state.upload_id,
            part_bytes: state.part_bytes,
            max_bytes: state.max_bytes,
            offset: state.offset,
            parts: state.parts,
        })
    }

    pub fn state(&self) -> ClipUploadState {
        ClipUploadState {
            upload_id: self.upload_id.clone(),
            part_bytes: self.part_bytes,
            max_bytes: self.max_bytes,
            total_bytes: self.total_bytes,
            offset: self.offset,
            parts: self.parts.clone(),
        }
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn parts(&self) -> &[ClipPart] {
        &self.parts
    }

    pub fn upload_file(
        &mut self,
        path: &Path,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<u64, CommunityError> {
        self.upload_file_with_state(path, on_progress, &mut |_| {})
    }

    fn upload_file_with_state(
        &mut self,
        path: &Path,
        on_progress: &mut dyn FnMut(u64, u64),
        on_state: &mut dyn FnMut(&ClipUploadState),
    ) -> Result<u64, CommunityError> {
        let mut file = File::open(path)
            .map_err(|_| CommunityError::Failed("This lap has no replay to upload.".to_owned()))?;
        let metadata = file
            .metadata()
            .map_err(|_| CommunityError::Failed("This lap has no replay to upload.".to_owned()))?;
        if !metadata.is_file() || metadata.len() != self.total_bytes {
            return Err(CommunityError::Failed(
                "The replay upload could not be resumed.".to_owned(),
            ));
        }
        file.seek(SeekFrom::Start(self.offset))
            .map_err(|error| CommunityError::Failed(error.to_string()))?;
        self.upload_reader(&mut file, on_progress, on_state)?;
        self.complete()
    }

    pub fn upload_bytes(
        &mut self,
        bytes: &[u8],
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> Result<u64, CommunityError> {
        if bytes.is_empty() {
            return Err(CommunityError::Failed(
                "This lap has no replay to upload.".to_owned(),
            ));
        }
        if bytes.len() as u64 != self.total_bytes {
            return Err(CommunityError::Failed(
                "The replay upload could not be resumed.".to_owned(),
            ));
        }
        let offset = usize::try_from(self.offset).map_err(|_| {
            CommunityError::Failed("The replay upload could not be resumed.".to_owned())
        })?;
        let mut cursor = Cursor::new(&bytes[offset..]);
        self.upload_reader(&mut cursor, on_progress, &mut |_| {})?;
        self.complete()
    }

    fn upload_reader(
        &mut self,
        reader: &mut dyn Read,
        on_progress: &mut dyn FnMut(u64, u64),
        on_state: &mut dyn FnMut(&ClipUploadState),
    ) -> Result<(), CommunityError> {
        while self.offset < self.total_bytes {
            let remaining = self.total_bytes - self.offset;
            let chunk_len = remaining.min(u64::from(self.part_bytes)) as usize;
            let mut chunk = vec![0u8; chunk_len];
            let mut read = 0;
            while read < chunk_len {
                let count = reader
                    .read(&mut chunk[read..])
                    .map_err(|error| CommunityError::Failed(error.to_string()))?;
                if count == 0 {
                    return Err(CommunityError::Failed(
                        "The replay upload could not be resumed.".to_owned(),
                    ));
                }
                read += count;
            }
            let part_number = self.parts.len() as u32 + 1;
            let part = self.api.put_clip_part(
                &self.server_id,
                &self.upload_id,
                part_number,
                self.offset,
                &chunk,
            )?;
            self.parts.push(part);
            self.offset += chunk_len as u64;
            on_progress(self.offset, self.total_bytes);
            let state = self.state();
            on_state(&state);
        }
        Ok(())
    }

    pub fn complete(&mut self) -> Result<u64, CommunityError> {
        if self.offset != self.total_bytes || self.parts.is_empty() {
            return Err(CommunityError::Failed(
                "This lap has no replay to upload.".to_owned(),
            ));
        }
        self.api.complete_clip(
            &self.server_id,
            &self.upload_id,
            &self.parts,
            self.total_bytes,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadFailure {
    pub error: CommunityError,
    pub state: Option<Box<ClipUploadState>>,
}

impl std::fmt::Display for UploadFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.error.display_message())
    }
}

impl std::error::Error for UploadFailure {}

pub fn upload_clip_file(
    api: &dyn CommunityApi,
    server_id: &str,
    path: &Path,
    state: Option<ClipUploadState>,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<(u64, ClipUploadState), UploadFailure> {
    upload_clip_file_with_state(api, server_id, path, state, on_progress, &mut |_| {})
}

pub fn upload_clip_file_with_state(
    api: &dyn CommunityApi,
    server_id: &str,
    path: &Path,
    state: Option<ClipUploadState>,
    on_progress: &mut dyn FnMut(u64, u64),
    on_state: &mut dyn FnMut(&ClipUploadState),
) -> Result<(u64, ClipUploadState), UploadFailure> {
    let metadata = std::fs::metadata(path).map_err(|_| UploadFailure {
        error: CommunityError::Failed("This lap has no replay to upload.".to_owned()),
        state: None,
    })?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(UploadFailure {
            error: CommunityError::Failed("This lap has no replay to upload.".to_owned()),
            state: None,
        });
    }
    let total = metadata.len();
    let mut uploader = match state {
        Some(state) => ClipUploader::resume(api, server_id, total, state)
            .map_err(|error| UploadFailure { error, state: None })?,
        None => ClipUploader::begin(api, server_id, total)
            .map_err(|error| UploadFailure { error, state: None })?,
    };
    let initial = uploader.state();
    on_state(&initial);
    match uploader.upload_file_with_state(path, on_progress, on_state) {
        Ok(bytes) => Ok((bytes, uploader.state())),
        Err(error) => Err(UploadFailure {
            error,
            state: Some(Box::new(uploader.state())),
        }),
    }
}
