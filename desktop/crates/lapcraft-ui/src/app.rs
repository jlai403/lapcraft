use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    Action, App, AppContext as _, Bounds, Context, Div, DragMoveEvent, Entity, ExternalPaths,
    FocusHandle, FontWeight, ImageSource, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem,
    MouseButton, MouseDownEvent, ObjectFit, PathBuilder, Pixels, QuitMode, Render, RenderImage,
    SharedString, Subscription, Task, TextAlign, TextRun, Window, actions, canvas, div, fill, img,
    point, prelude::*, px, relative, rgb, rgba, size,
};
use lapcraft_app::analytics::AnalyticsSender;
#[cfg(test)]
use lapcraft_app::secrets::MemorySecretStore;
use lapcraft_app::secrets::{CommunitySession, GRIDSTATS_API_KEY, SecretError, SecretStore};
use lapcraft_app::{
    AnalyticsGate, BuildChannel, BuildInfo, CaptureConfig, CaptureEvent, CaptureHandle,
    CaptureRuntime, Catalog, FileRoute, GridStatsClient, HttpTransport, LapEvent, LapEventType,
    LapStats, LibrarySort, PS5_ADDRESS_NOTICE, PlaybackClock, PostHogSender, ProfileError,
    PublishJob, PublishRuntime, RECEIVE_TOKEN_KEY, ReceiveRuntime, ReencodeEvent, ReencodeHandle,
    RefreshResult, ReplayHandle, SettingsSync, UpdateCheckCompletion, UpdateCoordinator,
    UpdateError, UpdateStatus, UpdateUnavailableReason, UreqCommunityTransport, UreqTransport,
    VerifiedUpdate, auto_tag_lap, capture_config_from_settings, classify_path, classify_urls,
    event_suggestions, fastest_per_track, format_lap_time, interpolate_sample, lap_events,
    lap_stats_line, merge_imported_profiles, refresh_events, refresh_profiles, repair_daily_tags,
    sort_summaries, speed_unit, speed_value, stale_driver_psns, start_capture, start_reencode,
    stats_at, update_check_due, update_unavailable_reason,
};
use lapcraft_community::{CommunityApi, HttpCommunityApi};
use lapcraft_domain::Sample;
use lapcraft_domain::clip::{LapClock, TrackAlignment, TrackProgress, TrackProgressTable};
use lapcraft_domain::events::{
    CachedEvent, EventGroupLap, EventStatus, event_groups, event_range_label,
};
use lapcraft_domain::profile::{
    DriverProfile, RATING_MAX_AGE_MS, needs_refresh, rating_with_age_label,
};
use lapcraft_formats::{
    EventKind, EventTag, LapOrigin, LapRecord, TyreCompound, export_csv,
    polyphony_region_folder_for_country, setup_label,
};
use lapcraft_platform::{
    ActivationPolicy, INSTANCE_SEND_RETRY_INTERVAL, INSTANCE_SEND_RETRY_TIMEOUT, InstallOutcome,
    InstallPlan, InstanceBridge, InstanceError, SingleInstance, UpdateDownloadError,
    UpdateDownloadEvent, UpdateDownloadHandle, UpdateFeedError, clear_staged_update,
    fetch_and_verify_update, install_verified_update, ruler_haptic_tick, start_update_download,
};
use lapcraft_playback::{PlaybackEngine, PlaybackOptions};
use lapcraft_storage::{
    AppPaths, DriverProfileStore, EventCacheFile, EventCacheStore, ImportReport, LapStore,
    LapSummary, LibraryGrouping, ProfileBook, PublishedAction, PublishedDenial, PublishedState,
    PublishedStatus, Settings, default_paths, export_archive, import_archive,
};

use crate::input::{
    Backspace, Copy, Cut, Delete, End, Home, Left, Paste, Right, SelectAll, SelectLeft,
    SelectRight, TextField,
};
use crate::replay_state::{ReplayImages, ReplayScreenState, rgba_render_image};
#[cfg(test)]
use crate::shell::NoopStatusItem;
use crate::shell::{
    ActivationConfig, AppServices, InstanceSource, Shell, ShellCommand, ShellOs, UpdateEnvironment,
    instance_bridge_path, launch_command, recover_update_on_startup, register_app_quit,
    update_staging_root,
};
use crate::theme;

#[cfg(test)]
mod community_tests;
mod community_ui;
mod phone_ui;
mod replay_ui;

actions!(
    lapcraft_app,
    [
        SelectLibrary,
        SelectCommunity,
        SelectRecord,
        SelectSettings,
        ToggleCommunityTab,
        CycleCommunityKind,
        CycleCommunitySort,
        CommunitySignIn,
        CommunitySignOut,
        RetryCommunity,
        LoadMoreCommunity,
        PublishSelected,
        UploadReplaySelected,
        UnpublishSelected,
        DownloadReplaySelected,
        RemoveFetchedSelected,
        ToggleSettingsSync,
        ToggleAnalyticsConsent,
        ToggleAutoPublish,
        CancelUpload,
        CancelDownload,
        ResendCommunityCode,
        SyncSettingsNow,
        OpenPalette,
        OpenHelp,
        CloseTop,
        FocusNext,
        FocusPrev,
        Primary,
        TextPrimary,
        TextNavigatePrev,
        TextNavigateNext,
        LibraryUp,
        LibraryDown,
        CycleSort,
        FocusSearch,
        RequestDelete,
        ImportBackup,
        BackToLibrary,
        TogglePlay,
        StepBack,
        StepForward,
        BigStepBack,
        BigStepForward,
        SeekStart,
        SeekEnd,
        CycleSpeed,
        ToggleLoop,
        PreviousBrake,
        NextBrake,
        ToggleHeader,
        ToggleGhost,
        CycleRulerZoom,
        ResetMapView,
        CompareLibrary,
        EditLap,
        CycleEditTyre,
        CycleEditTcs,
        CycleEditBrake,
        CycleEditEventKind,
        CycleEditEventSuggestion,
        CycleEditDriverSuggestion,
        SaveEdit,
        ExportLibrary,
        ExportCsv,
        SelectAllLaps,
        ClearExportSelection,
        ToggleDeveloperTools,
        RecordConnect,
        RecordCapture,
        ReplayImport,
        ReplayRetry,
        ReplayManual,
        ReplayReview,
        ReplayAdvanced,
        ReplayPresetNext,
        ReplayResolutionNext,
        ReplayCodecNext,
        ReplayKeyframesNext,
        ReplayAudioNext,
        ReplayDiscard,
        ReplaySave,
        ToggleUnits,
        ToggleHud,
        ToggleEventTags,
        RefreshEvents,
        SaveOwnerPsn,
        ClearOwnerProfile,
        RefreshOwnerProfile,
        SaveGridStatsKey,
        ClearGridStatsKey,
        RefreshStaleProfiles,
        SelectNextSavedProfile,
        SelectPreviousSavedProfile,
        RefreshSelectedSavedProfile,
        RemoveSelectedSavedProfile,
        CycleDefaultSpeed,
        CycleChartWindow,
        ToggleOpenEditAfterCapture,
        CycleLibraryGrouping,
        CopyDiagnostics,
        ImportArchivesFromSettings,
        ExportArchiveFromSettings,
        ToggleAnalyticsInternal,
        OpenGridStats,
        OpenGranTurismo,
        CheckForUpdates,
        FocusWindow,
        Quit,
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Library,
    Community,
    Record,
    Settings,
}

impl Section {
    const ALL: [Self; 4] = [Self::Library, Self::Community, Self::Record, Self::Settings];

    fn label(self) -> &'static str {
        match self {
            Self::Library => "Library",
            Self::Community => "Community",
            Self::Record => "Record",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DesktopOs {
    Macos,
    Linux,
    Windows,
}

fn current_desktop_os() -> DesktopOs {
    if cfg!(target_os = "macos") {
        DesktopOs::Macos
    } else if cfg!(target_os = "linux") {
        DesktopOs::Linux
    } else {
        DesktopOs::Windows
    }
}

fn secondary_modifier_for(os: DesktopOs) -> &'static str {
    match os {
        DesktopOs::Macos => "⌘",
        DesktopOs::Linux => "Super+",
        DesktopOs::Windows => "Ctrl+",
    }
}

pub(crate) fn secondary_modifier() -> &'static str {
    secondary_modifier_for(current_desktop_os())
}

fn platform_keystroke_for(keystroke: &str, os: DesktopOs) -> String {
    let modifier = match os {
        DesktopOs::Linux => "super-",
        DesktopOs::Macos | DesktopOs::Windows => "secondary-",
    };
    keystroke
        .split_whitespace()
        .map(|part| part.replacen("secondary-", modifier, 1))
        .collect::<Vec<_>>()
        .join(" ")
}

fn platform_keystroke(keystroke: &str) -> String {
    platform_keystroke_for(keystroke, current_desktop_os())
}

pub(crate) fn shift_modifier() -> &'static str {
    if cfg!(target_os = "macos") {
        "⇧"
    } else {
        "Shift+"
    }
}

pub(crate) fn mod_shortcut(key: &str) -> String {
    format!("{}{key}", secondary_modifier())
}

pub(crate) fn shift_shortcut(key: &str) -> String {
    format!("{}{key}", shift_modifier())
}

pub(crate) fn mod_shift_shortcut(key: &str) -> String {
    format!("{}{}{key}", secondary_modifier(), shift_modifier())
}

const ONBOARDING_CARD_WIDTH: f32 = 412.0;
const ONBOARDING_CARD_HEIGHT: f32 = 204.0;

#[derive(Clone, Copy, Debug)]
struct OnboardingRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl OnboardingRect {
    fn right(self) -> f32 {
        self.x + self.w
    }

    fn bottom(self) -> f32 {
        self.y + self.h
    }

    fn center_x(self) -> f32 {
        self.x + self.w / 2.0
    }

    fn center_y(self) -> f32 {
        self.y + self.h / 2.0
    }

    fn expand(self, amount: f32) -> Self {
        Self {
            x: self.x - amount,
            y: self.y - amount,
            w: self.w + amount * 2.0,
            h: self.h + amount * 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnboardingSide {
    Left,
    Top,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnboardingStep {
    Welcome,
    OpenLap,
    Player,
    ComparePick,
    Compare,
    Record,
    Community,
    Settings,
    CommandPalette,
}

impl OnboardingStep {
    const ORDER: [Self; 9] = [
        Self::Welcome,
        Self::OpenLap,
        Self::Player,
        Self::ComparePick,
        Self::Compare,
        Self::Record,
        Self::Community,
        Self::Settings,
        Self::CommandPalette,
    ];

    fn index(self) -> usize {
        Self::ORDER
            .iter()
            .position(|step| *step == self)
            .unwrap_or(0)
    }

    fn previous(self) -> Option<Self> {
        let index = self.index();
        index.checked_sub(1).map(|index| Self::ORDER[index])
    }

    fn next(self) -> Option<Self> {
        Self::ORDER.get(self.index() + 1).copied()
    }

    fn requires_action(self) -> bool {
        matches!(
            self,
            Self::OpenLap | Self::Player | Self::ComparePick | Self::CommandPalette
        )
    }

    fn title(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome to LapCraft",
            Self::OpenLap => "Open a lap",
            Self::Player => "Lap view",
            Self::ComparePick => "Pick a reference",
            Self::Compare => "Compare",
            Self::Record => "Record",
            Self::Community => "Community",
            Self::Settings => "Settings",
            Self::CommandPalette => "Command palette",
        }
    }

    fn body(self) -> &'static str {
        match self {
            Self::Welcome => "Your laps stay local. No account is needed.",
            Self::OpenLap => "Click a sample lap or press Enter to open it.",
            Self::Player => "Replay, telemetry, charts and track map.",
            Self::ComparePick => "Pick the other sample lap as the reference.",
            Self::Compare => "Both laps share the cursor across charts, map and delta.",
            Self::Record => "Connect to PS5 and capture a lap.",
            Self::Community => "Signed out by default. Sign in to publish or fetch laps.",
            Self::Settings => "Units, HUD, playback, replay quality and event tags.",
            Self::CommandPalette => "Every action is here.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Overlay {
    Palette,
    Help,
    Onboarding,
    ConfirmDelete,
    ImportArchive,
    EditLap,
    ExportArchive,
    RemoveProfile,
    QuitWarning,
    PublishLap,
    FetchLap,
    ConfirmUnpublish,
    ConfirmRemoveFetched,
    AutoPublishPrompt,
    UpdatePrompt,
    PhoneTransfer,
    ReceivedClip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuitWarningKind {
    Quit,
    CloseWindow,
}

impl QuitWarningKind {
    fn title(self) -> &'static str {
        match self {
            Self::Quit => "Quit while connected?",
            Self::CloseWindow => "Close while connected?",
        }
    }

    fn copy(self) -> &'static str {
        match self {
            Self::Quit => "Quitting disconnects from the PS5 and cancels any pending capture.",
            Self::CloseWindow => {
                "Closing LapCraft disconnects from the PS5 and cancels any pending capture."
            }
        }
    }

    fn confirm_label(self) -> &'static str {
        match self {
            Self::Quit => "Quit",
            Self::CloseWindow => "Close",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
struct Notice {
    text: String,
    kind: NoticeKind,
    expires_at: Instant,
}

impl Notice {
    fn new(text: impl Into<String>, kind: NoticeKind) -> Self {
        let ttl = match kind {
            NoticeKind::Info | NoticeKind::Success => Duration::from_millis(3500),
            NoticeKind::Error => Duration::from_millis(7000),
        };
        Self {
            text: text.into(),
            kind,
            expires_at: Instant::now() + ttl,
        }
    }
}

struct UpdateCheckMessage {
    manual: bool,
    result: Result<Option<VerifiedUpdate>, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaletteCommand {
    GoLibrary,
    GoCommunity,
    CommunitySignIn,
    CommunitySignOut,
    CommunityToggleTab,
    CycleCommunityKind,
    CycleCommunitySort,
    RetryCommunity,
    LoadMoreCommunity,
    PublishLap,
    UploadReplay,
    UnpublishLap,
    DownloadReplay,
    RemoveFetchedLap,
    ToggleSettingsSync,
    ToggleAnalyticsConsent,
    ToggleAutoPublish,
    RetrySessionPersistence,
    CancelUpload,
    CancelDownload,
    ResendSignInCode,
    SyncSettingsNow,
    OpenCommunityLapInBrowser,
    GoRecord,
    GoSettings,
    ImportBackup,
    Connect,
    Disconnect,
    CaptureLap,
    CancelCapture,
    OpenSelected,
    DeleteSelected,
    CycleSort,
    FocusSearch,
    TogglePlay,
    StepBack,
    StepForward,
    BigStepBack,
    BigStepForward,
    SeekStart,
    SeekEnd,
    CycleSpeed,
    ToggleLoop,
    PreviousBrake,
    NextBrake,
    ToggleHeader,
    ToggleGhost,
    CycleRulerZoom,
    ResetMapView,
    CompareLaps,
    EditLap,
    CycleEditEventSuggestion,
    CycleEditDriverSuggestion,
    ExportLibrary,
    ExportCsv,
    ToggleDeveloperTools,
    BackToLibrary,
    ToggleUnits,
    ToggleHud,
    SavePs5,
    ClearPs5,
    ShowHelp,
    ShowWelcomeTour,
    OpenReplay,
    ResumeReplaySync,
    RemoveReplay,
    SaveReplayClip,
    RetryHudSync,
    ManualReplayStart,
    ReviewReplayFrames,
    ToggleReplayQuality,
    CycleReplayPreset,
    CycleReplayResolution,
    CycleReplayCodec,
    CycleReplayKeyframes,
    CycleReplayAudio,
    DiscardPendingClip,
    CycleDefaultPreset,
    CycleDefaultResolution,
    CycleDefaultCodec,
    CycleDefaultKeyframes,
    CycleDefaultAudio,
    ToggleEventTags,
    RefreshEvents,
    SaveOwnerPsn,
    ClearOwnerProfile,
    RefreshOwnerProfile,
    SaveGridStatsKey,
    ClearGridStatsKey,
    RefreshStaleProfiles,
    SelectNextSavedProfile,
    SelectPreviousSavedProfile,
    RefreshSelectedSavedProfile,
    RemoveSelectedSavedProfile,
    CycleDefaultSpeed,
    CycleChartWindow,
    ToggleOpenEditAfterCapture,
    ToggleHideFromDock,
    CycleLibraryGrouping,
    CopyDiagnostics,
    ImportArchivesFromSettings,
    ExportArchiveFromSettings,
    ToggleAnalyticsInternal,
    OpenGridStats,
    OpenGranTurismo,
    CheckForUpdates,
    Quit,
}

impl PaletteCommand {
    const ALL: [Self; 107] = [
        Self::GoLibrary,
        Self::GoCommunity,
        Self::CommunitySignIn,
        Self::CommunitySignOut,
        Self::CommunityToggleTab,
        Self::CycleCommunityKind,
        Self::CycleCommunitySort,
        Self::RetryCommunity,
        Self::LoadMoreCommunity,
        Self::PublishLap,
        Self::UploadReplay,
        Self::UnpublishLap,
        Self::DownloadReplay,
        Self::RemoveFetchedLap,
        Self::ToggleSettingsSync,
        Self::ToggleAnalyticsConsent,
        Self::ToggleAutoPublish,
        Self::RetrySessionPersistence,
        Self::CancelUpload,
        Self::CancelDownload,
        Self::ResendSignInCode,
        Self::SyncSettingsNow,
        Self::OpenCommunityLapInBrowser,
        Self::GoRecord,
        Self::GoSettings,
        Self::ImportBackup,
        Self::Connect,
        Self::Disconnect,
        Self::CaptureLap,
        Self::CancelCapture,
        Self::OpenSelected,
        Self::DeleteSelected,
        Self::CycleSort,
        Self::FocusSearch,
        Self::TogglePlay,
        Self::StepBack,
        Self::StepForward,
        Self::BigStepBack,
        Self::BigStepForward,
        Self::SeekStart,
        Self::SeekEnd,
        Self::CycleSpeed,
        Self::ToggleLoop,
        Self::PreviousBrake,
        Self::NextBrake,
        Self::ToggleHeader,
        Self::ToggleGhost,
        Self::CycleRulerZoom,
        Self::ResetMapView,
        Self::CompareLaps,
        Self::EditLap,
        Self::CycleEditEventSuggestion,
        Self::CycleEditDriverSuggestion,
        Self::ExportLibrary,
        Self::ExportCsv,
        Self::ToggleDeveloperTools,
        Self::BackToLibrary,
        Self::ToggleUnits,
        Self::ToggleHud,
        Self::SavePs5,
        Self::ClearPs5,
        Self::ShowHelp,
        Self::ShowWelcomeTour,
        Self::OpenReplay,
        Self::ResumeReplaySync,
        Self::RemoveReplay,
        Self::SaveReplayClip,
        Self::RetryHudSync,
        Self::ManualReplayStart,
        Self::ReviewReplayFrames,
        Self::ToggleReplayQuality,
        Self::CycleReplayPreset,
        Self::CycleReplayResolution,
        Self::CycleReplayCodec,
        Self::CycleReplayKeyframes,
        Self::CycleReplayAudio,
        Self::DiscardPendingClip,
        Self::CycleDefaultPreset,
        Self::CycleDefaultResolution,
        Self::CycleDefaultCodec,
        Self::CycleDefaultKeyframes,
        Self::CycleDefaultAudio,
        Self::ToggleEventTags,
        Self::RefreshEvents,
        Self::SaveOwnerPsn,
        Self::ClearOwnerProfile,
        Self::RefreshOwnerProfile,
        Self::SaveGridStatsKey,
        Self::ClearGridStatsKey,
        Self::RefreshStaleProfiles,
        Self::SelectNextSavedProfile,
        Self::SelectPreviousSavedProfile,
        Self::RefreshSelectedSavedProfile,
        Self::RemoveSelectedSavedProfile,
        Self::CycleDefaultSpeed,
        Self::CycleChartWindow,
        Self::ToggleOpenEditAfterCapture,
        Self::ToggleHideFromDock,
        Self::CycleLibraryGrouping,
        Self::CopyDiagnostics,
        Self::ImportArchivesFromSettings,
        Self::ExportArchiveFromSettings,
        Self::ToggleAnalyticsInternal,
        Self::OpenGridStats,
        Self::OpenGranTurismo,
        Self::CheckForUpdates,
        Self::Quit,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::GoLibrary => "Go to Library",
            Self::GoCommunity => "Go to Community",
            Self::CommunitySignIn => "Sign in to Community",
            Self::CommunitySignOut => "Sign out of Community",
            Self::CommunityToggleTab => "Switch Community tab",
            Self::CycleCommunityKind => "Cycle Community kind filter",
            Self::CycleCommunitySort => "Cycle Community sort",
            Self::RetryCommunity => "Retry Community browse",
            Self::LoadMoreCommunity => "Load more Community laps",
            Self::PublishLap => "Publish selected lap",
            Self::UploadReplay => "Upload replay",
            Self::UnpublishLap => "Unpublish selected lap",
            Self::DownloadReplay => "Download replay",
            Self::RemoveFetchedLap => "Remove fetched lap from this device",
            Self::ToggleSettingsSync => "Toggle settings sync",
            Self::ToggleAnalyticsConsent => "Toggle usage analytics",
            Self::ToggleAutoPublish => "Toggle auto-publish for laps you own",
            Self::RetrySessionPersistence => "Retry saving sign-in",
            Self::CancelUpload => "Cancel publish or replay job",
            Self::CancelDownload => "Cancel replay download",
            Self::ResendSignInCode => "Send a new community sign in code",
            Self::SyncSettingsNow => "Sync settings now",
            Self::OpenCommunityLapInBrowser => "Open community lap in browser",
            Self::GoRecord => "Go to Record",
            Self::GoSettings => "Go to Settings",
            Self::ImportBackup => "Import library backup",
            Self::Connect => "Connect to PS5",
            Self::Disconnect => "Disconnect from PS5",
            Self::CaptureLap => "Capture this lap",
            Self::CancelCapture => "Cancel capture",
            Self::OpenSelected => "Open selected lap",
            Self::DeleteSelected => "Delete selected lap",
            Self::CycleSort => "Cycle library sort",
            Self::FocusSearch => "Search library",
            Self::TogglePlay => "Play or pause lap",
            Self::StepBack => "Step back 0.1 s",
            Self::StepForward => "Step forward 0.1 s",
            Self::BigStepBack => "Step back 1 s",
            Self::BigStepForward => "Step forward 1 s",
            Self::SeekStart => "Go to lap start",
            Self::SeekEnd => "Go to lap end",
            Self::CycleSpeed => "Cycle playback speed",
            Self::ToggleLoop => "Toggle playback loop",
            Self::PreviousBrake => "Jump to previous brake point",
            Self::NextBrake => "Jump to next brake point",
            Self::ToggleHeader => "Collapse or expand lap header",
            Self::ToggleGhost => "Toggle fastest lap ghost",
            Self::CycleRulerZoom => "Cycle ruler zoom",
            Self::ResetMapView => "Reset map view",
            Self::CompareLaps => "Compare laps",
            Self::EditLap => "Edit selected lap",
            Self::CycleEditEventSuggestion => "Cycle event suggestion",
            Self::CycleEditDriverSuggestion => "Cycle driver suggestion",
            Self::ExportLibrary => "Export library archive",
            Self::ExportCsv => "Export lap telemetry as CSV",
            Self::ToggleDeveloperTools => "Toggle developer tools",
            Self::BackToLibrary => "Back to library",
            Self::ToggleUnits => "Toggle imperial units",
            Self::ToggleHud => "Toggle telemetry HUD",
            Self::SavePs5 => "Save PS5 address",
            Self::ClearPs5 => "Clear PS5 address",
            Self::ShowHelp => "Show keyboard shortcuts",
            Self::ShowWelcomeTour => "Show welcome tour",
            Self::OpenReplay => "Add or replace replay",
            Self::ResumeReplaySync => "Resume replay sync",
            Self::RemoveReplay => "Remove replay from lap",
            Self::SaveReplayClip => "Save replay clip",
            Self::RetryHudSync => "Retry replay HUD sync",
            Self::ManualReplayStart => "Set replay start frame manually",
            Self::ReviewReplayFrames => "Review replay frames",
            Self::ToggleReplayQuality => "Toggle replay quality controls",
            Self::CycleReplayPreset => "Cycle replay quality preset",
            Self::CycleReplayResolution => "Cycle replay resolution",
            Self::CycleReplayCodec => "Cycle replay codec",
            Self::CycleReplayKeyframes => "Cycle replay keyframes",
            Self::CycleReplayAudio => "Cycle replay audio",
            Self::DiscardPendingClip => "Discard pending replay clip",
            Self::CycleDefaultPreset => "Cycle default replay preset",
            Self::CycleDefaultResolution => "Cycle default replay resolution",
            Self::CycleDefaultCodec => "Cycle default replay codec",
            Self::CycleDefaultKeyframes => "Cycle default replay keyframes",
            Self::CycleDefaultAudio => "Cycle default replay audio",
            Self::ToggleEventTags => "Toggle event tags",
            Self::RefreshEvents => "Refresh event tags",
            Self::SaveOwnerPsn => "Save owner PSN",
            Self::ClearOwnerProfile => "Clear owner profile",
            Self::RefreshOwnerProfile => "Refresh owner profile",
            Self::SaveGridStatsKey => "Save GridStats API key",
            Self::ClearGridStatsKey => "Clear GridStats API key",
            Self::RefreshStaleProfiles => "Refresh stale driver profiles",
            Self::SelectNextSavedProfile => "Select next saved profile",
            Self::SelectPreviousSavedProfile => "Select previous saved profile",
            Self::RefreshSelectedSavedProfile => "Refresh selected saved profile",
            Self::RemoveSelectedSavedProfile => "Remove selected saved profile",
            Self::CycleDefaultSpeed => "Cycle default playback speed",
            Self::CycleChartWindow => "Cycle chart window",
            Self::ToggleOpenEditAfterCapture => "Toggle open lap details after saving",
            Self::ToggleHideFromDock => "Toggle Hide from Dock",
            Self::CycleLibraryGrouping => "Cycle library grouping",
            Self::CopyDiagnostics => "Copy diagnostics",
            Self::ImportArchivesFromSettings => "Import library backup from settings",
            Self::ExportArchiveFromSettings => "Export library archive from settings",
            Self::ToggleAnalyticsInternal => "Toggle analytics internal",
            Self::OpenGridStats => "Open GT GridStats",
            Self::OpenGranTurismo => "Open Gran Turismo 7",
            Self::CheckForUpdates => "Check for updates",
            Self::Quit => "Quit LapCraft",
        }
    }
}

fn filter_palette(query: &str) -> Vec<PaletteCommand> {
    let query = query.trim().to_lowercase();
    PaletteCommand::ALL
        .into_iter()
        .filter(|command| query.is_empty() || command.label().to_lowercase().contains(&query))
        .collect()
}

struct PlayerVisuals {
    speed: Vec<(f32, f32)>,
    gear: Vec<(f32, f32)>,
    throttle: Vec<(f32, f32)>,
    brake: Vec<(f32, f32)>,
    track: Vec<(f32, f32)>,
    track_pedal: Vec<u32>,
    track_center: (f32, f32),
    track_span: f32,
}

struct GhostLap {
    lap_time_ms: i32,
    track: Vec<(f32, f32)>,
}

#[derive(Clone, Copy, Debug)]
struct MapCursor {
    point: (f32, f32),
    heading: f32,
    speed_mps: f32,
}

struct LibraryGroup {
    key: String,
    label: String,
    event: Option<EventTag>,
    status: Option<EventStatus>,
    laps: Vec<LapSummary>,
    best_lap_ms: i32,
}

struct PlayerState {
    lap_id: String,
    record: LapRecord,
    samples: Vec<Sample>,
    start_nanos: i64,
    duration_ms: i32,
    clock: PlaybackClock,
    stats: Option<LapStats>,
    visuals: PlayerVisuals,
    events: Vec<LapEvent>,
    ghost: Option<GhostLap>,
    last_tick: Instant,
    has_replay: bool,
    replay_path: Option<PathBuf>,
    replay: Option<PlaybackEngine>,
    replay_frame: Option<Arc<RenderImage>>,
    replay_error: Option<String>,
    lap_clock: LapClock,
    looping: bool,
    header_expanded: bool,
    show_ghost: bool,
    ruler_zoom: u8,
    map_follow: bool,
}

impl PlayerState {
    #[cfg(test)]
    fn load(lap_id: &str, record: LapRecord, raw_samples: Vec<Sample>, has_replay: bool) -> Self {
        Self::load_with_replay(lap_id, record, raw_samples, has_replay, None, 1.0)
    }

    fn load_with_replay(
        lap_id: &str,
        record: LapRecord,
        raw_samples: Vec<Sample>,
        has_replay: bool,
        replay_path: Option<PathBuf>,
        speed: f32,
    ) -> Self {
        Self::load_internal(
            lap_id,
            record,
            raw_samples,
            has_replay,
            replay_path,
            true,
            speed,
        )
    }

    fn load_compare(
        lap_id: &str,
        record: LapRecord,
        raw_samples: Vec<Sample>,
        has_replay: bool,
        replay_path: Option<PathBuf>,
        speed: f32,
    ) -> Self {
        let mut player = Self::load_internal(
            lap_id,
            record,
            raw_samples,
            has_replay,
            replay_path,
            false,
            speed,
        );
        player.pause();
        player
    }

    fn load_internal(
        lap_id: &str,
        record: LapRecord,
        raw_samples: Vec<Sample>,
        has_replay: bool,
        replay_path: Option<PathBuf>,
        audio: bool,
        speed: f32,
    ) -> Self {
        let mut start = record.start_tick_nanos;
        let mut end = record.end_tick_nanos;
        if end <= start && !raw_samples.is_empty() {
            start = raw_samples.first().map_or(0, |sample| sample.time_nanos);
            end = raw_samples.last().map_or(start, |sample| sample.time_nanos);
        }
        let mut samples: Vec<Sample> = if end > start {
            raw_samples
                .into_iter()
                .filter(|sample| sample.time_nanos >= start && sample.time_nanos <= end)
                .collect()
        } else {
            raw_samples
        };
        samples.sort_by_key(|sample| sample.time_nanos);
        let span_ms = if end > start {
            ((end - start) / 1_000_000) as i32
        } else {
            record.lap_time_ms
        };
        let duration_ms = if span_ms > 0 && (span_ms - record.lap_time_ms).abs() <= 2000 {
            span_ms
        } else {
            record.lap_time_ms.max(1)
        };
        let stats = stats_at(&samples, start, record.lap_time_ms);
        let visuals = build_visuals(&samples, start, end, record.lap_time_ms);
        let events = lap_events(&samples, start);
        let lap_clock = LapClock::for_trimmed_lap(
            record.lead_in_ms.max(0),
            record.lap_time_ms,
            duration_ms.max(1),
        );
        let mut replay_error = None;
        let replay = if has_replay {
            match replay_path.as_deref() {
                Some(path) => match open_player_replay(path, &lap_clock, duration_ms, audio, speed)
                {
                    Ok(engine) => Some(engine),
                    Err(error) => {
                        replay_error = Some(format!("Replay could not be opened: {error}"));
                        None
                    }
                },
                None => {
                    replay_error = Some("Replay clip is not available".to_owned());
                    None
                }
            }
        } else {
            None
        };
        let mut clock = PlaybackClock::new(duration_ms.max(1));
        clock.speed = speed;
        Self {
            lap_id: lap_id.to_owned(),
            record,
            samples,
            start_nanos: start,
            duration_ms: duration_ms.max(1),
            clock,
            stats,
            visuals,
            events,
            ghost: None,
            last_tick: Instant::now(),
            has_replay,
            replay_path,
            replay,
            replay_frame: None,
            replay_error,
            lap_clock,
            looping: false,
            header_expanded: true,
            show_ghost: true,
            ruler_zoom: 0,
            map_follow: true,
        }
    }

    fn update_record(&mut self, record: LapRecord) {
        self.record = record;
        self.lap_clock = LapClock::for_trimmed_lap(
            self.record.lead_in_ms.max(0),
            self.record.lap_time_ms,
            self.duration_ms.max(1),
        );
    }

    fn attach_replay(&mut self, path: PathBuf) {
        self.has_replay = true;
        self.replay_path = Some(path);
        self.reload_replay();
    }

    fn clear_replay(&mut self) {
        self.has_replay = false;
        self.replay = None;
        self.replay_frame = None;
        self.replay_error = None;
        self.replay_path = None;
    }

    fn attach_ghost(&mut self, store: &LapStore, library: &[LapSummary]) {
        let track_key = track_key_of(&self.record);
        let Some(best) = library
            .iter()
            .filter(|summary| summary.lap_id != self.lap_id && summary.track_key() == track_key)
            .min_by_key(|summary| summary.lap_time_ms)
            .cloned()
        else {
            self.ghost = None;
            return;
        };
        let Some(record) = store.load(&best.lap_id) else {
            self.ghost = None;
            return;
        };
        let mut samples = store.read_samples(&best.lap_id).unwrap_or_default();
        samples.sort_by_key(|sample| sample.time_nanos);
        let mut start = record.start_tick_nanos;
        let mut end = record.end_tick_nanos;
        if end <= start && !samples.is_empty() {
            start = samples.first().map_or(0, |sample| sample.time_nanos);
            end = samples.last().map_or(start, |sample| sample.time_nanos);
        }
        if end > start {
            samples.retain(|sample| sample.time_nanos >= start && sample.time_nanos <= end);
        }
        if samples.is_empty() {
            self.ghost = None;
            return;
        }
        let (center_x, center_z) = self.visuals.track_center;
        let span = self.visuals.track_span.max(1.0);
        let step = (samples.len() / 900).max(1);
        let mut track = Vec::new();
        let mut push = |sample: &Sample| {
            track.push((
                ((sample.position_x - center_x) / span + 0.5).clamp(0.0, 1.0),
                ((sample.position_z - center_z) / span + 0.5).clamp(0.0, 1.0),
            ));
        };
        for sample in samples.iter().step_by(step) {
            push(sample);
        }
        if samples.len() > 1
            && !(samples.len() - 1).is_multiple_of(step)
            && let Some(last) = samples.last()
        {
            push(last);
        }
        self.ghost = Some(GhostLap {
            lap_time_ms: record.lap_time_ms,
            track,
        });
    }

    fn reload_replay(&mut self) {
        self.replay = None;
        self.replay_frame = None;
        self.replay_error = None;
        let Some(path) = self.replay_path.as_deref() else {
            self.replay_error = Some("Replay clip is not available".to_owned());
            return;
        };
        match open_player_replay(
            path,
            &self.lap_clock,
            self.duration_ms,
            true,
            self.clock.speed,
        ) {
            Ok(engine) => self.replay = Some(engine),
            Err(error) => {
                self.replay_error = Some(format!("Replay could not be opened: {error}"));
            }
        }
    }

    fn clip_ms(&self) -> i64 {
        self.replay.as_ref().map_or_else(
            || self.lap_clock.clip_ms(self.clock.lap_time_ms),
            |replay| replay.position().as_millis().min(i64::MAX as u128) as i64,
        )
    }

    fn telemetry_ms(&self) -> i32 {
        self.lap_clock
            .telemetry_ms(self.clip_ms())
            .clamp(0, self.duration_ms)
    }

    fn display_lap_ms(&self) -> i32 {
        self.lap_clock
            .lap_ms(self.clip_ms())
            .clamp(0, self.record.lap_time_ms.max(0))
    }

    fn current_sample(&self) -> Option<Sample> {
        self.sample_at(self.telemetry_ms())
    }

    fn sample_at(&self, time_ms: i32) -> Option<Sample> {
        interpolate_sample(&self.samples, self.start_nanos, time_ms)
    }

    fn track_point_of(&self, sample: &Sample) -> (f32, f32) {
        let (center_x, center_z) = self.visuals.track_center;
        let span = self.visuals.track_span.max(1.0);
        (
            ((sample.position_x - center_x) / span + 0.5).clamp(0.0, 1.0),
            ((sample.position_z - center_z) / span + 0.5).clamp(0.0, 1.0),
        )
    }

    #[cfg(test)]
    fn cursor_fraction(&self) -> f32 {
        (self.telemetry_ms() as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
    }

    fn map_cursor_at(&self, time_ms: i32) -> Option<MapCursor> {
        let anchor = self.sample_at(time_ms)?;
        let ahead = self
            .sample_at(time_ms.saturating_add(MAP_FOLLOW_AHEAD_MS))
            .unwrap_or_else(|| anchor.clone());
        let dx = ahead.position_x - anchor.position_x;
        let depth = -(ahead.position_z - anchor.position_z);
        let heading = if dx == 0.0 && depth == 0.0 {
            0.0
        } else {
            depth.atan2(dx)
        };
        Some(MapCursor {
            point: self.track_point_of(&anchor),
            heading,
            speed_mps: anchor.speed_mps,
        })
    }

    fn has_steering(&self) -> bool {
        self.samples.iter().any(|sample| sample.steering.is_some())
    }

    fn toggle_play(&mut self) {
        if let Some(replay) = self.replay.as_mut() {
            replay.toggle();
            self.clock.playing = replay.is_playing();
        } else {
            self.clock.toggle_play();
        }
        self.last_tick = Instant::now();
    }

    fn pause(&mut self) {
        if let Some(replay) = self.replay.as_mut() {
            replay.pause();
        }
        self.clock.pause();
    }

    fn seek_telemetry(&mut self, target_ms: i32) {
        let target = target_ms.clamp(0, self.duration_ms);
        if let Some(replay) = self.replay.as_mut() {
            let clip_ms = self.lap_clock.clip_ms(target).max(0) as u64;
            replay.seek(Duration::from_millis(clip_ms));
            self.clock.lap_time_ms = target;
        } else {
            self.clock.seek(target);
        }
        self.last_tick = Instant::now();
    }

    fn step_ms(&mut self, delta_ms: i32) {
        let target = self.telemetry_ms().saturating_add(delta_ms);
        self.pause();
        self.seek_telemetry(target);
    }

    fn step_frames(&mut self, delta: i8) {
        if let Some(replay) = self.replay.as_mut() {
            replay.step_frame(delta);
            self.clock.playing = false;
            self.last_tick = Instant::now();
        }
    }

    fn set_speed(&mut self, speed: f32) {
        self.clock.speed = speed;
        if let Some(replay) = self.replay.as_mut() {
            replay.set_speed(speed);
        }
    }

    fn toggle_loop(&mut self) {
        self.looping = !self.looping;
        if let Some(replay) = self.replay.as_mut() {
            replay.set_looping(self.looping);
        }
    }

    fn tick_playback(&mut self) -> bool {
        let mut changed = false;
        let mut error = None;
        if let Some(replay) = self.replay.as_mut() {
            let tick = replay.tick(Instant::now());
            let had_frame = tick.frame.is_some();
            if let Some(frame) = tick.frame
                && let Some(image) = playback_frame_to_image(frame)
            {
                self.replay_frame = Some(image);
                changed = true;
            }
            self.clock.lap_time_ms = self
                .lap_clock
                .telemetry_ms(tick.position.as_millis().min(i64::MAX as u128) as i64)
                .clamp(0, self.duration_ms);
            self.clock.playing = replay.is_playing();
            self.clock.speed = replay.speed();
            if tick.looped || had_frame || tick.ended {
                changed = true;
            }
            if let Some(message) = tick.error {
                error = Some(message);
            }
        } else {
            let elapsed_ms = self.last_tick.elapsed().as_secs_f32() * 1000.0;
            if elapsed_ms > 0.0 {
                self.last_tick = Instant::now();
            }
            if self.clock.playing {
                self.clock.tick(elapsed_ms);
                if self.clock.lap_time_ms >= self.duration_ms {
                    if self.looping {
                        self.clock.lap_time_ms = 0;
                        self.clock.playing = true;
                    } else {
                        self.clock.lap_time_ms = self.duration_ms;
                        self.clock.playing = false;
                    }
                }
                changed = true;
            }
        }
        if let Some(message) = error {
            self.replay_error = Some(format!("Playback stopped: {message}"));
            self.replay = None;
            self.replay_frame = None;
            self.clock.playing = false;
        }
        changed
    }
}

fn open_player_replay(
    path: &std::path::Path,
    lap_clock: &LapClock,
    duration_ms: i32,
    audio: bool,
    speed: f32,
) -> Result<PlaybackEngine, lapcraft_playback::PlaybackError> {
    let start = lap_clock.start_frame_ms.max(0) as u64;
    let end = start.saturating_add(duration_ms.max(1) as u64);
    PlaybackEngine::open(
        path,
        PlaybackOptions {
            start: Duration::from_millis(start),
            end: Some(Duration::from_millis(end)),
            audio,
            speed,
            looping: false,
        },
    )
}

fn playback_frame_to_image(frame: lapcraft_playback::PlaybackFrame) -> Option<Arc<RenderImage>> {
    rgba_render_image(frame.width, frame.height, frame.data)
}

fn build_visuals(samples: &[Sample], start: i64, end: i64, lap_time_ms: i32) -> PlayerVisuals {
    let span_nanos = if end > start {
        end - start
    } else {
        (lap_time_ms.max(1) as i64) * 1_000_000
    };
    let step = (samples.len() / 700).max(1);
    let x_of =
        |sample: &Sample| ((sample.time_nanos - start) as f32 / span_nanos as f32).clamp(0.0, 1.0);
    let max_speed = samples
        .iter()
        .map(|sample| sample.speed_mps)
        .fold(1.0f32, f32::max)
        .max(1.0);
    let max_gear = samples
        .iter()
        .map(|sample| sample.gear.max(0) as f32)
        .fold(1.0f32, f32::max)
        .max(1.0);
    let mut speed = Vec::new();
    let mut gear = Vec::new();
    let mut throttle = Vec::new();
    let mut brake = Vec::new();
    let mut push = |sample: &Sample| {
        let x = x_of(sample);
        speed.push((x, (sample.speed_mps / max_speed).clamp(0.0, 1.0)));
        gear.push((x, (sample.gear.max(0) as f32 / max_gear).clamp(0.0, 1.0)));
        throttle.push((x, (sample.throttle as f32 / 255.0).clamp(0.0, 1.0)));
        brake.push((x, (sample.brake as f32 / 255.0).clamp(0.0, 1.0)));
    };
    for sample in samples.iter().step_by(step) {
        push(sample);
    }
    if samples.len() > 1
        && !(samples.len() - 1).is_multiple_of(step)
        && let Some(last) = samples.last()
    {
        push(last);
    }

    let min_x = samples
        .iter()
        .map(|sample| sample.position_x)
        .fold(f32::MAX, f32::min);
    let max_x = samples
        .iter()
        .map(|sample| sample.position_x)
        .fold(f32::MIN, f32::max);
    let min_z = samples
        .iter()
        .map(|sample| sample.position_z)
        .fold(f32::MAX, f32::min);
    let max_z = samples
        .iter()
        .map(|sample| sample.position_z)
        .fold(f32::MIN, f32::max);
    let (center_x, center_z) = if samples.is_empty() {
        (0.0, 0.0)
    } else {
        ((min_x + max_x) / 2.0, (min_z + max_z) / 2.0)
    };
    let track_span = if samples.is_empty() {
        1.0
    } else {
        (max_x - min_x).max(max_z - min_z).max(1.0)
    };
    let track_step = (samples.len() / 1400).max(1);
    let mut track = Vec::new();
    let mut track_pedal = Vec::new();
    let mut push_track = |sample: &Sample| {
        track.push((
            ((sample.position_x - center_x) / track_span + 0.5).clamp(0.0, 1.0),
            ((sample.position_z - center_z) / track_span + 0.5).clamp(0.0, 1.0),
        ));
        track_pedal.push(if sample.brake > 24 {
            theme::RED
        } else if sample.throttle > 48 {
            theme::MINT
        } else {
            theme::MUTED_DIM
        });
    };
    for sample in samples.iter().step_by(track_step) {
        push_track(sample);
    }
    if samples.len() > 1
        && !(samples.len() - 1).is_multiple_of(track_step)
        && let Some(last) = samples.last()
    {
        push_track(last);
    }
    PlayerVisuals {
        speed,
        gear,
        throttle,
        brake,
        track,
        track_pedal,
        track_center: (center_x, center_z),
        track_span,
    }
}

type ExportTask = Receiver<Result<(usize, u64, PathBuf), String>>;

enum SecretOperation {
    Load { generation: u64 },
    Save(String),
    Delete,
}

enum SecretOutcome {
    Loaded {
        generation: u64,
        result: Result<Option<String>, SecretError>,
    },
    Saved {
        value: String,
        prior_store_may_hold_key: bool,
        result: Result<(), SecretError>,
    },
    Deleted(Result<(), SecretError>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProfileFetchKind {
    Owner,
    Stale,
    Single,
}

struct ProfileFetchOutcome {
    kind: ProfileFetchKind,
    results: Vec<(String, Result<DriverProfile, ProfileError>)>,
}

const DEFAULT_PLAYBACK_SPEEDS: [f32; 4] = [0.5, 1.0, 1.5, 2.0];
const RULER_FRAME_MS: i32 = 33;
const CHART_WINDOW_OPTIONS: [i32; 4] = [2, 3, 5, 10];
const MAP_FOLLOW_AHEAD_MS: i32 = 250;
const MAP_DEPTH_SCALE: f32 = 0.35;
const MAP_FOLLOW_ANCHOR_Y: f32 = 0.78;
const MAP_FOLLOW_ZOOM: f32 = 8.0;

#[derive(Clone, Copy)]
struct RulerDragState {
    start_x: f32,
    start_ms: i32,
    duration_ms: i32,
    span_ms: i32,
    last_ms: i32,
    started: bool,
}

struct RulerDragMarker;

struct RulerPaintData {
    duration: i32,
    start_ms: i32,
    end_ms: i32,
    cursor_ms: i32,
    events: Vec<(i32, u32)>,
    compact: bool,
}

struct RulerDragGhost;

impl Render for RulerDragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn ruler_drag_target(
    start_ms: i32,
    delta_x: f32,
    width: f32,
    span_ms: i32,
    duration_ms: i32,
) -> i32 {
    let width = width.max(1.0);
    let span = span_ms.max(1) as f32;
    let raw = start_ms as f32 - delta_x / width * span;
    let snapped = ((raw / RULER_FRAME_MS as f32).round() * RULER_FRAME_MS as f32) as i32;
    snapped.clamp(0, duration_ms.max(1))
}
const GRIDSTATS_URL: &str = "https://gt-gridstats.com";
const GRAN_TURISMO_URL: &str = "https://www.gran-turismo.com";
const SEED_LAPS_VERSION: i32 = 1;
const SEED_LAPS_ARCHIVE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../android/app/src/main/assets/seed-laps.zip"
));

fn seed_laps(store: &LapStore) -> bool {
    let before: HashSet<String> = store.list_ids().into_iter().collect();
    if import_archive(store.root_dir(), SEED_LAPS_ARCHIVE).is_err() {
        return false;
    }
    let now = time::OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let new_ids: Vec<String> = store
        .list_ids()
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect();
    for (index, id) in new_ids.iter().enumerate() {
        let Some(mut record) = store.load(id) else {
            continue;
        };
        let stamp = now - time::Duration::minutes(index as i64 * 2);
        if let Ok(formatted) = stamp.format(&time::format_description::well_known::Rfc3339) {
            record.captured_at = formatted
                .strip_suffix("+00:00")
                .map(|prefix| format!("{prefix}Z"))
                .unwrap_or(formatted);
            let _ = store.save(id, &record);
        }
    }
    !new_ids.is_empty()
}
const SESSION_ONLY_NOTICE: &str =
    "Saved for this session. System credential storage is unavailable.";

struct ChartPair {
    primary: Vec<(f32, f32)>,
    reference: Vec<(f32, f32)>,
}

struct CompareCharts {
    brake: ChartPair,
    throttle: ChartPair,
    speed: ChartPair,
    rpm: ChartPair,
    gear: ChartPair,
}

struct CompareState {
    primary: PlayerState,
    reference: PlayerState,
    primary_table: Option<TrackProgressTable>,
    reference_table: Option<TrackProgressTable>,
    alignment: Option<TrackAlignment>,
    charts: CompareCharts,
    reference_track: Vec<(f32, f32)>,
    reference_cursor_ms: i32,
    last_reference_seek_ms: Option<i32>,
}

impl CompareState {
    fn sync_reference(&mut self) -> bool {
        let primary_ms = self.primary.telemetry_ms();
        let reference_ms = compare_reference_cursor(
            self.primary_table.as_ref(),
            primary_ms,
            self.reference_table.as_ref(),
            self.reference.duration_ms,
            self.alignment.as_ref(),
        );
        self.reference_cursor_ms = reference_ms;
        let clip_ms = self
            .reference
            .lap_clock
            .clip_ms(reference_ms)
            .clamp(0, i64::from(i32::MAX)) as i32;
        let mut changed = false;
        if self.last_reference_seek_ms != Some(clip_ms) {
            if let Some(replay) = self.reference.replay.as_mut() {
                replay.pause();
                replay.seek(Duration::from_millis(clip_ms.max(0) as u64));
            }
            self.last_reference_seek_ms = Some(clip_ms);
            changed = true;
        }
        changed |= self.reference.tick_playback();
        changed
    }

    fn tick(&mut self) -> bool {
        let mut changed = self.primary.tick_playback();
        changed |= self.sync_reference();
        changed
    }
}

fn compare_reference_cursor(
    primary_table: Option<&TrackProgressTable>,
    primary_cursor_ms: i32,
    reference_table: Option<&TrackProgressTable>,
    reference_lap_time_ms: i32,
    alignment: Option<&TrackAlignment>,
) -> i32 {
    let percent = primary_table.map_or(0.0, |table| table.percent_at(primary_cursor_ms));
    alignment
        .map(|alignment| alignment.reference_time_at(percent, reference_lap_time_ms))
        .or_else(|| {
            reference_table.map(|table| table.time_at_percent(percent, reference_lap_time_ms))
        })
        .unwrap_or(0)
}

fn build_compare_charts(
    primary: &PlayerState,
    reference: &PlayerState,
    alignment: Option<&TrackAlignment>,
    primary_table: Option<&TrackProgressTable>,
    reference_table: Option<&TrackProgressTable>,
) -> CompareCharts {
    let primary_start = primary.start_nanos;
    let primary_end = if primary.record.end_tick_nanos > primary_start {
        primary.record.end_tick_nanos
    } else {
        primary
            .samples
            .last()
            .map_or(primary_start, |sample| sample.time_nanos)
    };
    let primary_span = if primary_end > primary_start {
        primary_end - primary_start
    } else {
        i64::from(primary.duration_ms.max(1)) * 1_000_000
    };
    let primary_duration = primary.duration_ms.max(1);
    let primary_x = |sample: &Sample| {
        ((sample.time_nanos - primary_start) as f32 / primary_span as f32).clamp(0.0, 1.0)
    };
    let reference_start = reference.start_nanos;
    let reference_end = if reference.record.end_tick_nanos > reference_start {
        reference.record.end_tick_nanos
    } else {
        reference
            .samples
            .last()
            .map_or(reference_start, |sample| sample.time_nanos)
    };
    let reference_span = if reference_end > reference_start {
        reference_end - reference_start
    } else {
        i64::from(reference.duration_ms.max(1)) * 1_000_000
    };
    let reference_x = |index: usize, sample: &Sample| -> f32 {
        let percent = alignment
            .map(|alignment| alignment.axis_percent_of_sample(index))
            .or_else(|| reference_table.map(|table| table.percent_of_sample(index)))
            .unwrap_or_else(|| {
                ((sample.time_nanos - reference_start) as f32 / reference_span as f32 * 100.0)
                    .clamp(0.0, 100.0)
            });
        let ms = primary_table
            .map(|table| table.time_at_percent(percent, primary_duration))
            .unwrap_or_else(|| (percent / 100.0 * primary_duration as f32).round() as i32);
        (ms as f32 / primary_duration as f32).clamp(0.0, 1.0)
    };
    let max_speed = primary
        .samples
        .iter()
        .chain(reference.samples.iter())
        .map(|sample| sample.speed_mps)
        .fold(1.0f32, f32::max)
        .max(1.0);
    let max_rpm = primary
        .samples
        .iter()
        .chain(reference.samples.iter())
        .map(|sample| sample.rpm)
        .fold(1.0f32, f32::max)
        .max(1.0);
    let max_gear = primary
        .samples
        .iter()
        .chain(reference.samples.iter())
        .map(|sample| sample.gear.max(0) as f32)
        .fold(1.0f32, f32::max)
        .max(1.0);
    let pair = |primary_value: &dyn Fn(&Sample) -> f32,
                reference_value: &dyn Fn(&Sample) -> f32| {
        let mut pair = ChartPair {
            primary: Vec::new(),
            reference: Vec::new(),
        };
        let primary_step = (primary.samples.len() / 900).max(1);
        let mut push_primary = |sample: &Sample| {
            pair.primary
                .push((primary_x(sample), primary_value(sample).clamp(0.0, 1.0)));
        };
        for sample in primary.samples.iter().step_by(primary_step) {
            push_primary(sample);
        }
        if primary.samples.len() > 1
            && !(primary.samples.len() - 1).is_multiple_of(primary_step)
            && let Some(last) = primary.samples.last()
        {
            push_primary(last);
        }
        let reference_step = (reference.samples.len() / 900).max(1);
        for (index, sample) in reference.samples.iter().enumerate().step_by(reference_step) {
            pair.reference.push((
                reference_x(index, sample),
                reference_value(sample).clamp(0.0, 1.0),
            ));
        }
        if reference.samples.len() > 1
            && !(reference.samples.len() - 1).is_multiple_of(reference_step)
            && let Some(last) = reference.samples.last()
        {
            let index = reference.samples.len() - 1;
            pair.reference.push((
                reference_x(index, last),
                reference_value(last).clamp(0.0, 1.0),
            ));
        }
        pair
    };
    CompareCharts {
        brake: pair(
            &|sample: &Sample| sample.brake as f32 / 255.0,
            &|sample: &Sample| sample.brake as f32 / 255.0,
        ),
        throttle: pair(
            &|sample: &Sample| sample.throttle as f32 / 255.0,
            &|sample: &Sample| sample.throttle as f32 / 255.0,
        ),
        speed: pair(
            &|sample: &Sample| sample.speed_mps / max_speed,
            &|sample: &Sample| sample.speed_mps / max_speed,
        ),
        rpm: pair(
            &|sample: &Sample| sample.rpm / max_rpm,
            &|sample: &Sample| sample.rpm / max_rpm,
        ),
        gear: pair(
            &|sample: &Sample| sample.gear.max(0) as f32 / max_gear,
            &|sample: &Sample| sample.gear.max(0) as f32 / max_gear,
        ),
    }
}

pub(crate) struct AppState {
    paths: AppPaths,
    store: LapStore,
    catalog: Arc<Catalog>,
    transport: Arc<dyn HttpTransport>,
    secrets: Arc<dyn SecretStore>,
    activation: Arc<dyn ActivationPolicy>,
    hide_from_dock_supported: bool,
    profile_store: DriverProfileStore,
    profile_book: ProfileBook,
    event_cache_store: EventCacheStore,
    event_cache: EventCacheFile,
    device_country_code: Option<String>,
    gridstats_key: Option<String>,
    credential_store_may_hold_key: bool,
    gridstats_key_session_only: bool,
    secret_generation: u64,
    secret_pending_saves: usize,
    key_storage_available: bool,
    key_status: Option<String>,
    event_status: Option<String>,
    profile_status: Option<String>,
    profile_selected: usize,
    event_refresh_task: Option<Receiver<RefreshResult>>,
    event_refresh_waiting_for_key: bool,
    profile_task: Option<Receiver<ProfileFetchOutcome>>,
    secret_task: Option<Receiver<SecretOutcome>>,
    secret_queue: Vec<SecretOperation>,
    diagnostics: String,
    pending_remove_psn: Option<String>,
    community_api: Arc<dyn CommunityApi>,
    community_session: Arc<CommunitySession>,
    publish_runtime: Arc<PublishRuntime>,
    last_publish_jobs: Vec<PublishJob>,
    community: community_ui::CommunityUi,
    settings_sync: SettingsSync,
    analytics: AnalyticsGate,
    settings: Settings,
    settings_path: PathBuf,
    section: Section,
    library: Vec<LapSummary>,
    library_selected: usize,
    sort: LibrarySort,
    player: Option<PlayerState>,
    compare: Option<CompareState>,
    ruler_drag: Option<RulerDragState>,
    compare_mode: bool,
    compare_primary_id: Option<String>,
    capture: Arc<CaptureRuntime>,
    receive_runtime: Arc<ReceiveRuntime>,
    receive_token: Option<String>,
    received_clip: Option<PathBuf>,
    received_clip_lap_id: Option<String>,
    received_clip_in_use: Option<PathBuf>,
    commands: Sender<ShellCommand>,
    notice: Option<Notice>,
    overlay: Option<Overlay>,
    quit_warning: Option<QuitWarningKind>,
    onboarding_step: Option<OnboardingStep>,
    onboarding_primary_id: Option<String>,
    onboarding_reference_id: Option<String>,
    overlay_focus: Vec<Option<FocusHandle>>,
    palette_selected: usize,
    update_environment: UpdateEnvironment,
    update_coordinator: UpdateCoordinator,
    update_check_task: Option<Receiver<UpdateCheckMessage>>,
    update_download: Option<UpdateDownloadHandle>,
    update_install_task: Option<Receiver<Result<InstallOutcome, String>>>,
    update_install_plan: Option<InstallPlan>,
    pending_delete: Option<String>,
    import_task: Option<Receiver<Result<ImportReport, String>>>,
    export_selected: HashSet<String>,
    export_selected_index: usize,
    export_task: Option<ExportTask>,
    edit_lap_id: Option<String>,
    edit_track_field: Entity<TextField>,
    edit_driver_field: Entity<TextField>,
    edit_event_field: Entity<TextField>,
    edit_tyre: Option<TyreCompound>,
    edit_tcs: Option<i32>,
    edit_brake_balance: Option<i32>,
    edit_event_kind: EventKind,
    edit_original_event: Option<EventTag>,
    edit_event_suggestions: Vec<CachedEvent>,
    edit_event_suggestion_index: Option<usize>,
    edit_driver_suggestions: Vec<String>,
    edit_driver_suggestion_index: Option<usize>,
    reencode_job: Option<ReencodeHandle>,
    reencode_lap_id: Option<String>,
    reencode_progress: f32,
    reencode_result: Option<bool>,
    reencode_message: Option<String>,
    version_taps: u32,
    version_taps_started: Instant,
    replay_screen: Option<ReplayScreenState>,
    replay_images: ReplayImages,
    replay_job: Option<ReplayHandle>,
    stills_job: Option<ReplayHandle>,
    focus_handle: FocusHandle,
    nav_handles: Vec<FocusHandle>,
    search_field: Entity<TextField>,
    ps5_field: Entity<TextField>,
    owner_field: Entity<TextField>,
    gridstats_field: Entity<TextField>,
    import_field: Entity<TextField>,
    palette_field: Entity<TextField>,
    community_search_field: Entity<TextField>,
    community_email_field: Entity<TextField>,
    community_code_field: Entity<TextField>,
    overlay_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _tick_task: Task<()>,
}

impl AppState {
    #[cfg(test)]
    fn new(paths: AppPaths, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_with_paths(paths, window, cx)
    }

    #[cfg(test)]
    fn new_with_paths(paths: AppPaths, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        Self::new_with_services_and_transport(
            services,
            Arc::new(UreqTransport::new()),
            None,
            window,
            cx,
        )
    }

    pub(crate) fn new_with_services(
        services: Arc<AppServices>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_services_and_transport(
            services,
            Arc::new(UreqTransport::new()),
            lapcraft_platform::device_country_code(),
            window,
            cx,
        )
    }

    #[cfg(test)]
    fn new_with_services_and_country(
        paths: AppPaths,
        secrets: Arc<dyn SecretStore>,
        transport: Arc<dyn HttpTransport>,
        device_country_code: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let services = Arc::new(AppServices::new(
            paths,
            secrets,
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        Self::new_with_services_and_transport(services, transport, device_country_code, window, cx)
    }

    #[cfg(test)]
    fn new_with_platform(
        paths: AppPaths,
        secrets: Arc<dyn SecretStore>,
        transport: Arc<dyn HttpTransport>,
        device_country_code: Option<String>,
        activation: ActivationConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let services = Arc::new(AppServices::new(
            paths,
            secrets,
            Arc::new(CaptureRuntime::new()),
            activation,
            Arc::new(NoopStatusItem),
        ));
        Self::new_with_services_and_transport(services, transport, device_country_code, window, cx)
    }

    #[cfg(test)]
    fn new_with_community(
        paths: AppPaths,
        secrets: Arc<dyn SecretStore>,
        transport: Arc<dyn HttpTransport>,
        community_api: Arc<dyn CommunityApi>,
        analytics_sender: Arc<dyn AnalyticsSender>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let services = Arc::new(AppServices::new(
            paths,
            secrets,
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        Self::new_with_services_and_transport_inner(
            services,
            transport,
            None,
            Some(community_api),
            Some(analytics_sender),
            window,
            cx,
        )
    }

    fn new_with_services_and_transport(
        services: Arc<AppServices>,
        transport: Arc<dyn HttpTransport>,
        device_country_code: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_services_and_transport_inner(
            services,
            transport,
            device_country_code,
            None,
            None,
            window,
            cx,
        )
    }

    fn new_with_services_and_transport_inner(
        services: Arc<AppServices>,
        transport: Arc<dyn HttpTransport>,
        device_country_code: Option<String>,
        community_api: Option<Arc<dyn CommunityApi>>,
        analytics_sender: Option<Arc<dyn AnalyticsSender>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let AppServices {
            paths,
            catalog,
            runtime,
            receive,
            secrets,
            community_session,
            publish_runtime: _,
            activation,
            status: _,
            analytics: service_analytics,
            commands,
            command_rx: _,
            update: update_environment,
        } = services.as_ref();
        let paths = paths.clone();
        let catalog = catalog.clone();
        let runtime = runtime.clone();
        let receive_runtime = receive.clone();
        let secrets = secrets.clone();
        let receive_token = secrets.get(RECEIVE_TOKEN_KEY).ok().flatten();
        let community_session = community_session.clone();
        let service_analytics = service_analytics.clone();
        let commands = commands.clone();
        let update_environment = update_environment.clone();
        let ActivationConfig {
            policy: activation_policy,
            hide_from_dock_supported,
        } = activation.clone();
        let store = LapStore::new(paths.data_dir.clone());
        let settings_path = paths.config_dir.join("settings.json");
        let mut settings = Settings::load(&settings_path);
        let update_coordinator = UpdateCoordinator::new();
        let community_api = community_api.unwrap_or_else(|| {
            let session = community_session.clone();
            Arc::new(HttpCommunityApi::new(
                BuildInfo::current().api_base,
                UreqCommunityTransport::new(),
                move || session.token(),
            ))
        });
        let publish_runtime = services.publish_runtime(community_api.clone());
        let initial_publish_jobs = publish_runtime.jobs();
        let analytics_sender = analytics_sender.or(service_analytics).unwrap_or_else(|| {
            Arc::new(PostHogSender::from_build_env(
                transport.clone(),
                BuildInfo::current().channel.as_str(),
            ))
        });
        let analytics = AnalyticsGate::new(analytics_sender, &settings);
        let settings_sync = SettingsSync::load(paths.cache_dir.join("settings_sync.json"));
        let profile_store = DriverProfileStore::new(&paths.config_dir);
        let profile_book = profile_store.load();
        let event_cache_store = EventCacheStore::new(&paths.cache_dir);
        let event_cache = event_cache_store.load();
        let initial_account_id = community_session.account_id();
        let existing_laps = !store.list_ids().is_empty();
        let existing_install = settings.first_run_complete || existing_laps;
        if existing_install && !settings.onboarding_complete {
            settings.onboarding_complete = true;
            settings.seed_version = settings.seed_version.max(SEED_LAPS_VERSION);
            let _ = settings.save(&settings_path);
        }
        if !existing_install && settings.seed_version < SEED_LAPS_VERSION && seed_laps(&store) {
            settings.seed_version = SEED_LAPS_VERSION;
            let _ = settings.save(&settings_path);
        }
        let summaries = store.summaries(initial_account_id.as_deref());
        let _ = repair_daily_tags(&store, &summaries);
        let library = store.summaries(initial_account_id.as_deref());
        if !library.is_empty() && !settings.first_run_complete {
            settings.first_run_complete = true;
            let _ = settings.save(&settings_path);
        }
        let focus_handle = cx.focus_handle().tab_stop(false);
        let nav_handles = Section::ALL
            .iter()
            .enumerate()
            .map(|(index, _)| {
                cx.focus_handle()
                    .tab_index((index + 1) as isize)
                    .tab_stop(true)
            })
            .collect();
        let search_field =
            cx.new(|cx| TextField::new(cx, "search-field", "Search track, car or driver", 4));
        let ps5_field = cx.new(|cx| TextField::new(cx, "ps5-field", "192.168.1.50", 4));
        let owner_field = cx.new(|cx| TextField::new(cx, "owner-field", "Your PSN ID", 4));
        let gridstats_field =
            cx.new(|cx| TextField::new(cx, "gridstats-field", "GridStats API key", 4));
        let import_field =
            cx.new(|cx| TextField::new(cx, "import-field", "Path to library backup .zip", 4));
        let palette_field = cx.new(|cx| TextField::new(cx, "palette-field", "Type a command", 4));
        let community_search_field =
            cx.new(|cx| TextField::new(cx, "community-search-field", "Track, car or driver", 4));
        let community_email_field =
            cx.new(|cx| TextField::new(cx, "community-email-field", "Email", 4));
        let community_code_field =
            cx.new(|cx| TextField::new(cx, "community-code-field", "Sign in code", 4));
        let edit_track_field = cx.new(|cx| TextField::new(cx, "edit-track-field", "Track", 4));
        let edit_driver_field =
            cx.new(|cx| TextField::new(cx, "edit-driver-field", "Driver PSN", 4));
        let edit_event_field = cx.new(|cx| TextField::new(cx, "edit-event-field", "Event", 4));
        let overlay_handle = cx.focus_handle().tab_index(5).tab_stop(false);
        let search_sub = cx.observe(&search_field, |this, _, cx| {
            this.library_selected = 0;
            cx.notify();
        });
        let palette_sub = cx.observe(&palette_field, |this, _, cx| {
            this.palette_selected = 0;
            cx.notify();
        });
        let community_search_sub = cx.observe(&community_search_field, |this, _, cx| {
            this.community.browse_selected = 0;
            cx.notify();
        });
        window.focus(&focus_handle, cx);
        let executor = cx.background_executor().clone();
        let tick_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(16)).await;
                let alive = this.update_in(cx, |app, window, cx| app.tick(window, cx));
                match alive {
                    Ok(()) => {}
                    Err(_) => return,
                }
            }
        });
        let app = Self {
            paths,
            store,
            catalog,
            transport,
            secrets,
            activation: activation_policy,
            hide_from_dock_supported,
            profile_store,
            profile_book,
            event_cache_store,
            event_cache,
            device_country_code,
            gridstats_key: None,
            credential_store_may_hold_key: true,
            gridstats_key_session_only: false,
            secret_generation: 0,
            secret_pending_saves: 0,
            key_storage_available: true,
            key_status: None,
            event_status: None,
            profile_status: None,
            profile_selected: 0,
            event_refresh_task: None,
            event_refresh_waiting_for_key: false,
            profile_task: None,
            secret_task: None,
            secret_queue: vec![SecretOperation::Load { generation: 0 }],
            diagnostics: String::new(),
            pending_remove_psn: None,
            community_api,
            community_session,
            publish_runtime,
            last_publish_jobs: initial_publish_jobs,
            community: community_ui::CommunityUi::default(),
            settings_sync,
            analytics,
            settings,
            settings_path,
            section: Section::Library,
            library,
            library_selected: 0,
            sort: LibrarySort::Newest,
            player: None,
            compare: None,
            ruler_drag: None,
            compare_mode: false,
            compare_primary_id: None,
            capture: runtime,
            receive_runtime,
            receive_token,
            received_clip: None,
            received_clip_lap_id: None,
            received_clip_in_use: None,
            commands,
            notice: None,
            overlay: None,
            quit_warning: None,
            onboarding_step: None,
            onboarding_primary_id: None,
            onboarding_reference_id: None,
            overlay_focus: Vec::new(),
            palette_selected: 0,
            update_environment,
            update_coordinator,
            update_check_task: None,
            update_download: None,
            update_install_task: None,
            update_install_plan: None,
            pending_delete: None,
            import_task: None,
            export_selected: HashSet::new(),
            export_selected_index: 0,
            export_task: None,
            edit_lap_id: None,
            edit_track_field,
            edit_driver_field,
            edit_event_field,
            edit_tyre: None,
            edit_tcs: None,
            edit_brake_balance: None,
            edit_event_kind: EventKind::Daily,
            edit_original_event: None,
            edit_event_suggestions: Vec::new(),
            edit_event_suggestion_index: None,
            edit_driver_suggestions: Vec::new(),
            edit_driver_suggestion_index: None,
            reencode_job: None,
            reencode_lap_id: None,
            reencode_progress: 0.0,
            reencode_result: None,
            reencode_message: None,
            version_taps: 0,
            version_taps_started: Instant::now(),
            replay_screen: None,
            replay_images: ReplayImages::new(),
            replay_job: None,
            stills_job: None,
            focus_handle,
            nav_handles,
            search_field,
            ps5_field,
            owner_field,
            gridstats_field,
            import_field,
            palette_field,
            community_search_field,
            community_email_field,
            community_code_field,
            overlay_handle,
            _subscriptions: vec![search_sub, palette_sub, community_search_sub],
            _tick_task: tick_task,
        };
        let mut app = app;
        if app.hide_from_dock_supported {
            app.activation.set(app.settings.hide_from_dock);
        }
        app.backfill_library_metadata();
        app.ensure_account_identity(cx);
        app.start_next_secret_op();
        app.maybe_start_stale_event_refresh(cx);
        app.refresh_diagnostics();
        app.maybe_start_update_check(false, cx);
        app.poll_publish_jobs(window, cx);
        if !app.settings.onboarding_complete {
            app.open_onboarding(window, cx);
        }
        app
    }

    #[cfg(test)]
    pub(crate) fn capture_runtime(&self) -> Arc<CaptureRuntime> {
        self.capture.clone()
    }

    #[cfg(test)]
    pub(crate) fn quit_warning(&self) -> Option<QuitWarningKind> {
        self.quit_warning
    }

    #[cfg(test)]
    pub(crate) fn library_ids(&self) -> Vec<String> {
        self.library.iter().map(|lap| lap.lap_id.clone()).collect()
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = self
            .notice
            .as_ref()
            .is_some_and(|notice| Instant::now() >= notice.expires_at);
        if changed {
            self.notice = None;
        }
        if let Some(player) = self.player.as_mut() {
            changed |= player.tick_playback();
        }
        if let Some(compare) = self.compare.as_mut() {
            changed |= compare.tick();
        }
        for event in self.capture.poll_events() {
            changed = true;
            self.handle_capture_event(event, window, cx);
        }
        if let Some(task) = self.import_task.as_ref() {
            match task.try_recv() {
                Ok(result) => {
                    self.import_task = None;
                    changed = true;
                    match result {
                        Ok(report) => {
                            let imported_profiles =
                                merge_imported_profiles(&mut self.profile_book, &report);
                            if imported_profiles > 0
                                && let Err(error) = self.save_profile_book()
                            {
                                self.set_notice(error, NoticeKind::Error);
                            } else {
                                let kind = if report.failed > 0 {
                                    NoticeKind::Info
                                } else {
                                    NoticeKind::Success
                                };
                                self.set_notice(
                                    format!(
                                        "Backup imported: {} laps, {} skipped, {} failed",
                                        report.laps, report.skipped, report.failed
                                    ),
                                    kind,
                                );
                            }
                            self.refresh_library();
                            self.backfill_library_metadata();
                            self.refresh_diagnostics();
                            cx.notify();
                        }
                        Err(error) => {
                            self.set_notice(error, NoticeKind::Error);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.import_task = None;
                    changed = true;
                    self.set_notice("Backup import stopped unexpectedly", NoticeKind::Error);
                }
            }
        }
        if let Some(task) = self.export_task.as_ref() {
            match task.try_recv() {
                Ok(result) => {
                    self.export_task = None;
                    changed = true;
                    match result {
                        Ok((laps, bytes, path)) => {
                            if self.overlay == Some(Overlay::ExportArchive) {
                                self.close_overlay(window, cx);
                            }
                            self.set_notice(
                                format!(
                                    "Exported {laps} {} · {} to {}",
                                    if laps == 1 { "lap" } else { "laps" },
                                    format_bytes(bytes),
                                    path.display()
                                ),
                                NoticeKind::Success,
                            );
                        }
                        Err(error) => self.set_notice(error, NoticeKind::Error),
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.export_task = None;
                    changed = true;
                    self.set_notice("Library export stopped unexpectedly", NoticeKind::Error);
                }
            }
        }
        let mut reencode_events = Vec::new();
        if let Some(handle) = self.reencode_job.as_ref() {
            while let Ok(event) = handle.events.try_recv() {
                reencode_events.push(event);
            }
        }
        for event in reencode_events {
            changed = true;
            match event {
                ReencodeEvent::Progress { lap_id, fraction } => {
                    if self.reencode_lap_id.as_deref() == Some(lap_id.as_str()) {
                        self.reencode_progress = fraction;
                    }
                }
                ReencodeEvent::Finished { lap_id, result } => {
                    self.reencode_job = None;
                    self.reencode_progress = 1.0;
                    self.reencode_result = Some(result.is_ok());
                    let message = match &result {
                        Ok(()) => "Re-encoded with 0.1 s keyframes.".to_owned(),
                        Err(error) => format!("Re-encode failed. {error}"),
                    };
                    self.reencode_message = Some(message.clone());
                    if result.is_ok() {
                        let path = self
                            .store
                            .lap_dir(&lap_id)
                            .ok()
                            .map(|dir| dir.join("replay.mp4"));
                        if let Some(player) = self.player.as_mut()
                            && player.lap_id == lap_id
                            && let Some(path) = path.as_ref()
                        {
                            player.attach_replay(path.clone());
                        }
                        if let Some(compare) = self.compare.as_mut() {
                            let target = if compare.primary.lap_id == lap_id {
                                Some((true, path.clone()))
                            } else if compare.reference.lap_id == lap_id {
                                Some((false, path.clone()))
                            } else {
                                None
                            };
                            if let Some((primary, path)) = target
                                && let Some(path) = path
                            {
                                if primary {
                                    compare.primary.attach_replay(path);
                                } else {
                                    compare.reference.attach_replay(path);
                                }
                            }
                        }
                        self.refresh_library();
                        if self.overlay != Some(Overlay::EditLap) {
                            self.set_notice(message, NoticeKind::Success);
                        }
                    } else if self.overlay != Some(Overlay::EditLap) {
                        self.set_notice(message, NoticeKind::Error);
                    }
                }
            }
        }
        if self.poll_secret_task(cx) {
            changed = true;
        }
        if self.poll_event_refresh_task(cx) {
            changed = true;
        }
        if self.poll_profile_task(cx) {
            changed = true;
        }
        if self.poll_replay_jobs(cx) {
            changed = true;
        }
        if self.poll_publish_jobs(window, cx) {
            changed = true;
        }
        if self.poll_community_tasks(window, cx) {
            changed = true;
        }
        if self.poll_update_tasks(window, cx) {
            changed = true;
        }
        self.maybe_start_update_check(false, cx);
        if changed {
            cx.notify();
        }
    }

    fn handle_capture_event(
        &mut self,
        event: CaptureEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            CaptureEvent::State(_) => {}
            CaptureEvent::LapSaved {
                lap_id,
                lap_time_ms,
            } => {
                self.auto_tag_saved_lap(&lap_id);
                self.refresh_library();
                self.set_notice(
                    format!("Lap saved · {}", format_lap_time(lap_time_ms)),
                    NoticeKind::Success,
                );
                if self.settings.open_edit_after_capture {
                    self.open_edit_lap(&lap_id, window, cx);
                }
                self.maybe_start_stale_event_refresh(cx);
                self.auto_publish_saved_lap(&lap_id, cx);
            }
            CaptureEvent::Error(error) => {
                self.set_notice(error, NoticeKind::Error);
            }
            CaptureEvent::Stopped => {}
        }
    }

    fn auto_tag_saved_lap(&mut self, lap_id: &str) {
        let Some(record) = self.store.load(lap_id) else {
            return;
        };
        let created_at_ms = parse_rfc3339_ms(&record.captured_at).unwrap_or(0);
        auto_tag_lap(
            &self.store,
            lap_id,
            record.car_code,
            &record.track_label,
            created_at_ms,
            record.lap_count,
            record.tyre,
            &self.catalog,
            &self.event_cache_store,
            self.settings.event_tags,
        );
    }

    fn current_account_id(&self) -> Option<String> {
        if self.community_signed_in() {
            self.community_session.account_id()
        } else {
            None
        }
    }

    fn refresh_library(&mut self) {
        let account_id = self.current_account_id();
        let summaries = self.store.summaries(account_id.as_deref());
        if repair_daily_tags(&self.store, &summaries) {
            self.library = self.store.summaries(account_id.as_deref());
        } else {
            self.library = summaries;
        }
        let count = self.library.len();
        if count == 0 {
            self.library_selected = 0;
        } else if self.library_selected >= count {
            self.library_selected = count - 1;
        }
    }

    fn car_label(&self, car_code: i32, car_name: &str) -> String {
        if let Some(name) = self.catalog.car_name(car_code) {
            return name.to_owned();
        }
        let stored = car_name.trim();
        if !stored.is_empty() {
            stored.to_owned()
        } else {
            format!("Car #{car_code}")
        }
    }

    fn backfill_library_metadata(&mut self) {
        let mut changed = false;
        for summary in self.library.clone() {
            let needs_track = summary.track_id.trim().is_empty()
                && (summary.track_label.trim().is_empty()
                    || summary.track_label == "Unknown track");
            let needs_car = summary.car_name.trim().is_empty();
            if !needs_track && !needs_car {
                continue;
            }
            let Some(mut record) = self.store.load(&summary.lap_id) else {
                continue;
            };
            let mut record_changed = false;
            if needs_car && let Some(name) = self.catalog.car_name(record.car_code) {
                record.car_name = name.to_owned();
                record_changed = true;
            }
            if needs_track {
                let samples = self.store.read_samples(&summary.lap_id).unwrap_or_default();
                let matched = self.catalog.identify(&samples);
                if let Some(track_id) = matched.official_id {
                    record.track_id = track_id;
                    record_changed = true;
                }
                if let Some(name) = matched.name {
                    record.track_label = name;
                    record_changed = true;
                }
            }
            if record_changed && self.store.save(&summary.lap_id, &record).is_ok() {
                changed = true;
            }
        }
        if changed {
            let account_id = self.current_account_id();
            self.library = self.store.summaries(account_id.as_deref());
        }
    }

    fn set_section(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::UpdatePrompt) {
            return;
        }
        self.section = section;
        self.player = None;
        self.community_clear_overlay_state();
        self.overlay = None;
        self.close_replay_screen();
        if section == Section::Settings {
            let ps5 = self.settings.ps5_ip.clone();
            self.ps5_field
                .update(cx, |field, cx| field.set_text(&ps5, window, cx));
            let owner = self.profile_book.owner_psn.clone().unwrap_or_default();
            self.owner_field
                .update(cx, |field, cx| field.set_text(&owner, window, cx));
            self.gridstats_field
                .update(cx, |field, cx| field.clear(window, cx));
            self.on_settings_section_entered(cx);
        }
        if section == Section::Library {
            self.ensure_account_identity(cx);
            self.refresh_library();
            self.maybe_start_stale_event_refresh(cx);
        }
        if section == Section::Community {
            self.on_community_section_entered(cx);
            if self.community_signed_in() {
                window.focus(&self.focus_handle, cx);
            } else {
                self.open_account_focus(window, cx);
            }
        } else {
            window.focus(&self.focus_handle, cx);
        }
        self.analytics.capture(
            "screen_viewed",
            vec![("screen".to_owned(), section.label().to_lowercase())],
        );
        cx.notify();
    }

    pub(crate) fn set_notice(&mut self, text: impl Into<String>, kind: NoticeKind) {
        self.notice = Some(Notice::new(text, kind));
    }

    #[cfg(test)]
    pub(crate) fn notice_text(&self) -> Option<&str> {
        self.notice.as_ref().map(|notice| notice.text.as_str())
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) -> bool {
        match self.settings.save(&self.settings_path) {
            Ok(()) => {
                self.after_settings_saved(cx);
                cx.notify();
                true
            }
            Err(error) => {
                self.set_notice(
                    format!("Could not save settings: {error}"),
                    NoticeKind::Error,
                );
                false
            }
        }
    }

    fn library_filtered_summaries(&self, cx: &App) -> Vec<LapSummary> {
        let query = self.search_field.read(cx).content().trim().to_lowercase();
        let filtered: Vec<LapSummary> = self
            .library
            .iter()
            .filter(|summary| {
                if query.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {} {} {}",
                    summary.track_label,
                    summary.track_id,
                    summary.car_name,
                    summary.driver_psn_id.as_deref().unwrap_or(""),
                    summary
                        .event
                        .as_ref()
                        .map(|event| event.label.as_str())
                        .unwrap_or("")
                )
                .to_lowercase();
                haystack.contains(&query)
            })
            .cloned()
            .collect();
        let sorted = sort_summaries(&filtered, self.sort);
        if self.compare_mode
            && let Some(primary) = self
                .compare_primary_id
                .as_ref()
                .and_then(|id| self.library.iter().find(|summary| &summary.lap_id == id))
        {
            sorted
                .into_iter()
                .filter(|summary| {
                    summary.lap_id != primary.lap_id && summary.can_compare_with(primary)
                })
                .collect()
        } else {
            sorted
        }
    }

    fn library_groups(&self, cx: &App) -> Vec<LibraryGroup> {
        let sorted = self.library_filtered_summaries(cx);
        match self.settings.library_grouping {
            LibraryGrouping::Event => {
                if sorted.is_empty() {
                    return Vec::new();
                }
                let summaries: HashMap<String, LapSummary> = sorted
                    .iter()
                    .map(|summary| (summary.lap_id.clone(), summary.clone()))
                    .collect();
                let group_laps: Vec<EventGroupLap> = sorted
                    .iter()
                    .map(|summary| EventGroupLap {
                        lap_id: summary.lap_id.clone(),
                        event: summary.event.clone(),
                        lap_time_ms: summary.lap_time_ms,
                        captured_at_ms: parse_rfc3339_ms(&summary.created_at).unwrap_or(i64::MAX),
                    })
                    .collect();
                event_groups(&group_laps, &self.event_cache.events, current_time_ms())
                    .into_iter()
                    .map(|group| {
                        let laps: Vec<LapSummary> = group
                            .laps
                            .iter()
                            .filter_map(|lap| summaries.get(&lap.lap_id).cloned())
                            .collect();
                        let label = group
                            .tag
                            .as_ref()
                            .map_or_else(|| "No event".to_owned(), |tag| tag.label.clone());
                        LibraryGroup {
                            key: group.key,
                            label,
                            event: group.tag,
                            status: Some(group.status),
                            laps,
                            best_lap_ms: group.best_lap_ms,
                        }
                    })
                    .collect()
            }
            LibraryGrouping::Track => {
                let mut groups: Vec<LibraryGroup> = Vec::new();
                for summary in sorted {
                    let key = summary.track_key();
                    let label = if summary.track_label.trim().is_empty() {
                        "Unknown track".to_owned()
                    } else {
                        summary.track_label.clone()
                    };
                    if let Some(group) = groups.iter_mut().find(|group| group.key == key) {
                        group.best_lap_ms = group.best_lap_ms.min(summary.lap_time_ms);
                        group.laps.push(summary);
                    } else {
                        let best_lap_ms = summary.lap_time_ms;
                        groups.push(LibraryGroup {
                            key,
                            label,
                            event: None,
                            status: None,
                            laps: vec![summary],
                            best_lap_ms,
                        });
                    }
                }
                groups
            }
        }
    }

    fn library_rows(&self, cx: &App) -> Vec<LapSummary> {
        self.library_groups(cx)
            .into_iter()
            .flat_map(|group| group.laps)
            .collect()
    }

    fn move_library_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.section != Section::Library || self.player.is_some() || self.overlay.is_some() {
            return;
        }
        let count = self.library_rows(cx).len();
        if count == 0 {
            return;
        }
        let current = self.library_selected.min(count - 1) as isize;
        self.library_selected = (current + delta).rem_euclid(count as isize) as usize;
        cx.notify();
    }

    fn open_selected_lap(&mut self, cx: &mut Context<Self>) {
        let _ = self.open_lap_by_selected(cx);
    }

    fn open_lap_by_selected(&mut self, cx: &mut Context<Self>) -> Option<()> {
        let rows = self.library_rows(cx);
        let summary = rows.get(self.library_selected)?.clone();
        self.activate_library_row(&summary.lap_id, cx);
        Some(())
    }

    fn activate_library_row(&mut self, lap_id: &str, cx: &mut Context<Self>) {
        if self.compare_mode {
            self.pick_compare_lap(lap_id, cx);
        } else {
            self.open_lap(lap_id, cx);
        }
    }

    fn pick_compare_lap(&mut self, lap_id: &str, cx: &mut Context<Self>) {
        let Some(summary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .cloned()
        else {
            return;
        };
        let Some(primary_id) = self.compare_primary_id.clone() else {
            self.compare_primary_id = Some(lap_id.to_owned());
            self.library_selected = 0;
            self.set_notice(
                format!(
                    "Primary selected: {}. Pick a compare lap.",
                    format_lap_time(summary.lap_time_ms)
                ),
                NoticeKind::Info,
            );
            cx.notify();
            return;
        };
        if primary_id == lap_id {
            self.set_notice("Pick another lap to compare", NoticeKind::Info);
            cx.notify();
            return;
        }
        let Some(primary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == primary_id)
            .cloned()
        else {
            self.compare_primary_id = None;
            return;
        };
        if !summary.can_compare_with(&primary) {
            let message = if let Some(event) = primary.event.as_ref() {
                format!("Pick another lap in {}", event.label)
            } else {
                format!("Pick another lap on {}", primary.track_label)
            };
            self.set_notice(message, NoticeKind::Info);
            cx.notify();
            return;
        }
        self.open_compare(&primary_id, lap_id, cx);
    }

    fn build_player(&self, lap_id: &str, audio: bool) -> Option<PlayerState> {
        let record = self.store.load(lap_id)?;
        let samples = self.store.read_samples(lap_id).unwrap_or_default();
        let has_replay = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .is_some_and(|summary| summary.has_replay);
        let replay_path = has_replay
            .then(|| {
                self.store
                    .lap_dir(lap_id)
                    .ok()
                    .map(|dir| dir.join("replay.mp4"))
            })
            .flatten();
        Some(if audio {
            PlayerState::load_with_replay(
                lap_id,
                record,
                samples,
                has_replay,
                replay_path,
                self.settings.default_playback_speed,
            )
        } else {
            PlayerState::load_compare(
                lap_id,
                record,
                samples,
                has_replay,
                replay_path,
                self.settings.default_playback_speed,
            )
        })
    }

    fn open_compare(&mut self, primary_id: &str, reference_id: &str, cx: &mut Context<Self>) {
        let Some(mut primary) = self.build_player(primary_id, true) else {
            self.set_notice("Could not read primary lap", NoticeKind::Error);
            return;
        };
        let Some(mut reference) = self.build_player(reference_id, false) else {
            self.set_notice("Could not read reference lap", NoticeKind::Error);
            return;
        };
        primary.pause();
        reference.pause();
        let primary_table = TrackProgress::table(&primary.samples, primary.start_nanos);
        let reference_table = TrackProgress::table(&reference.samples, reference.start_nanos);
        let alignment =
            TrackProgress::align(&primary.samples, &reference.samples, reference.start_nanos);
        let charts = build_compare_charts(
            &primary,
            &reference,
            alignment.as_ref(),
            primary_table.as_ref(),
            reference_table.as_ref(),
        );
        let step = (reference.samples.len() / 900).max(1);
        let mut reference_track = Vec::new();
        for sample in reference.samples.iter().step_by(step) {
            reference_track.push(primary.track_point_of(sample));
        }
        if reference.samples.len() > 1
            && !(reference.samples.len() - 1).is_multiple_of(step)
            && let Some(last) = reference.samples.last()
        {
            reference_track.push(primary.track_point_of(last));
        }
        let mut compare = CompareState {
            primary,
            reference,
            primary_table,
            reference_table,
            alignment,
            charts,
            reference_track,
            reference_cursor_ms: 0,
            last_reference_seek_ms: None,
        };
        compare.sync_reference();
        self.compare = Some(compare);
        self.player = None;
        self.compare_mode = false;
        self.compare_primary_id = None;
        if self.onboarding_step.is_some() {
            self.onboarding_primary_id = Some(primary_id.to_owned());
            self.onboarding_reference_id = Some(reference_id.to_owned());
            self.onboarding_step = Some(OnboardingStep::Compare);
            self.overlay = Some(Overlay::Onboarding);
        } else {
            self.overlay = None;
        }
        cx.notify();
    }

    fn start_compare_from_player(&mut self, cx: &mut Context<Self>) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let primary_id = player.lap_id.clone();
        self.player = None;
        self.compare_mode = true;
        self.compare_primary_id = Some(primary_id);
        self.section = Section::Library;
        self.library_selected = 0;
        self.refresh_library();
        if self.onboarding_step == Some(OnboardingStep::Player) {
            self.onboarding_step = Some(OnboardingStep::ComparePick);
            self.overlay = Some(Overlay::Onboarding);
        }
        self.set_notice("Primary selected. Pick a compare lap.", NoticeKind::Info);
        cx.notify();
    }

    fn close_compare(&mut self, cx: &mut Context<Self>) {
        self.compare = None;
        cx.notify();
    }

    fn open_lap(&mut self, lap_id: &str, cx: &mut Context<Self>) {
        self.ensure_account_identity(cx);
        let Some(mut player) = self.build_player(lap_id, true) else {
            self.set_notice("Could not read lap metadata", NoticeKind::Error);
            return;
        };
        player.attach_ghost(&self.store, &self.library);
        self.player = Some(player);
        self.compare = None;
        if self.onboarding_step == Some(OnboardingStep::OpenLap) {
            self.onboarding_primary_id = Some(lap_id.to_owned());
            self.onboarding_step = Some(OnboardingStep::Player);
        }
        self.overlay = self
            .onboarding_step
            .is_some()
            .then_some(Overlay::Onboarding);
        cx.notify();
    }

    fn close_player(&mut self, cx: &mut Context<Self>) {
        self.player = None;
        cx.notify();
    }

    fn require_library_selected(&self, cx: &App) -> Option<LapSummary> {
        let rows = self.library_rows(cx);
        rows.get(self.library_selected).cloned()
    }

    fn cycle_sort(&mut self, cx: &mut Context<Self>) {
        let index = LibrarySort::ALL
            .iter()
            .position(|sort| *sort == self.sort)
            .unwrap_or(0);
        self.sort = LibrarySort::ALL[(index + 1) % LibrarySort::ALL.len()];
        self.library_selected = 0;
        self.set_notice(
            format!("Sorted by {}", self.sort.label().to_lowercase()),
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn request_delete_selected(&mut self, cx: &mut Context<Self>) {
        let Some(summary) = self.require_library_selected(cx) else {
            return;
        };
        self.pending_delete = Some(summary.lap_id);
        self.overlay_focus.push(None);
        self.overlay = Some(Overlay::ConfirmDelete);
        cx.notify();
    }

    fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(lap_id) = self.pending_delete.take() else {
            return;
        };
        self.publish_runtime.cancel_for_lap(&lap_id);
        self.publish_runtime.forget_server_id(&lap_id);
        let deleted = self.store.delete(&lap_id);
        self.overlay = None;
        self.refresh_library();
        if deleted {
            self.set_notice("Lap deleted", NoticeKind::Success);
        } else {
            self.set_notice("Could not delete lap", NoticeKind::Error);
        }
        cx.notify();
    }

    fn first_run_active(&self) -> bool {
        self.library.is_empty() && !self.settings.first_run_complete
    }

    fn complete_first_run(&mut self, cx: &mut Context<Self>) {
        if self.settings.first_run_complete {
            return;
        }
        self.settings.first_run_complete = true;
        if !self.save_settings(cx) {
            self.settings.first_run_complete = false;
        }
    }

    fn open_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.onboarding_step = Some(OnboardingStep::Welcome);
        self.overlay_focus.push(window.focused(cx));
        self.overlay = Some(Overlay::Onboarding);
        window.focus(&self.overlay_handle, cx);
        cx.notify();
    }

    fn start_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        self.section = Section::Library;
        self.player = None;
        self.compare = None;
        self.compare_mode = false;
        self.compare_primary_id = None;
        self.library_selected = 0;
        self.onboarding_primary_id = None;
        self.onboarding_reference_id = None;
        self.refresh_library();
        self.open_onboarding(window, cx);
    }

    fn complete_onboarding(&mut self, cx: &mut Context<Self>) -> bool {
        let previous_first_run = self.settings.first_run_complete;
        let previous_onboarding = self.settings.onboarding_complete;
        self.settings.first_run_complete = true;
        self.settings.onboarding_complete = true;
        if self.save_settings(cx) {
            true
        } else {
            self.settings.first_run_complete = previous_first_run;
            self.settings.onboarding_complete = previous_onboarding;
            false
        }
    }

    fn skip_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.complete_onboarding(cx) {
            return;
        }
        self.onboarding_step = None;
        self.onboarding_primary_id = None;
        self.onboarding_reference_id = None;
        self.compare_mode = false;
        self.compare_primary_id = None;
        self.close_overlay(window, cx);
        self.set_section(Section::Library, window, cx);
        cx.notify();
    }

    fn finish_onboarding_to_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.complete_onboarding(cx) {
            return;
        }
        self.onboarding_step = None;
        self.onboarding_primary_id = None;
        self.onboarding_reference_id = None;
        self.close_overlay(window, cx);
        self.set_section(Section::Library, window, cx);
        self.open_overlay(Overlay::Palette, window, cx);
    }

    fn onboarding_show_section(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step = self.onboarding_step;
        self.set_section(section, window, cx);
        self.onboarding_step = step;
        self.overlay = Some(Overlay::Onboarding);
        window.focus(&self.overlay_handle, cx);
    }

    fn onboarding_clear_lap_views(&mut self) {
        self.player = None;
        self.compare = None;
        self.compare_mode = false;
        self.compare_primary_id = None;
    }

    fn go_to_onboarding_step(
        &mut self,
        step: OnboardingStep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match step {
            OnboardingStep::Welcome | OnboardingStep::OpenLap => {
                self.onboarding_clear_lap_views();
                self.onboarding_step = Some(step);
                self.onboarding_show_section(Section::Library, window, cx);
            }
            OnboardingStep::Player => {
                let primary = self.onboarding_primary_id.clone();
                if let Some(primary) = primary {
                    self.player = None;
                    self.compare = None;
                    self.compare_mode = false;
                    self.compare_primary_id = None;
                    self.section = Section::Library;
                    self.refresh_library();
                    self.onboarding_step = Some(OnboardingStep::Player);
                    self.overlay = Some(Overlay::Onboarding);
                    self.open_lap(&primary, cx);
                    self.onboarding_step = Some(OnboardingStep::Player);
                } else {
                    self.onboarding_step = Some(OnboardingStep::OpenLap);
                    self.onboarding_show_section(Section::Library, window, cx);
                }
            }
            OnboardingStep::ComparePick => {
                let primary = self.onboarding_primary_id.clone();
                self.player = None;
                self.compare = None;
                self.compare_mode = true;
                self.compare_primary_id = primary;
                self.section = Section::Library;
                self.onboarding_step = Some(OnboardingStep::ComparePick);
                self.refresh_library();
                self.library_selected = 0;
                self.overlay = Some(Overlay::Onboarding);
                window.focus(&self.overlay_handle, cx);
            }
            OnboardingStep::Compare => {
                let primary = self.onboarding_primary_id.clone();
                let reference = self.onboarding_reference_id.clone();
                if let (Some(primary), Some(reference)) = (primary, reference) {
                    self.onboarding_step = Some(OnboardingStep::ComparePick);
                    self.open_compare(&primary, &reference, cx);
                    self.onboarding_step = Some(OnboardingStep::Compare);
                    self.overlay = Some(Overlay::Onboarding);
                } else {
                    self.onboarding_step = Some(OnboardingStep::ComparePick);
                    self.onboarding_show_section(Section::Library, window, cx);
                }
            }
            OnboardingStep::Record
            | OnboardingStep::Community
            | OnboardingStep::Settings
            | OnboardingStep::CommandPalette => {
                self.onboarding_clear_lap_views();
                let section = match step {
                    OnboardingStep::Record => Section::Record,
                    OnboardingStep::Community => Section::Community,
                    OnboardingStep::Settings => Section::Settings,
                    _ => Section::Library,
                };
                self.onboarding_step = Some(step);
                self.onboarding_show_section(section, window, cx);
            }
        }
        self.onboarding_step = Some(step);
        self.overlay = Some(Overlay::Onboarding);
        window.focus(&self.overlay_handle, cx);
        cx.notify();
    }

    fn onboarding_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.onboarding_step else {
            return;
        };
        if step.requires_action() {
            return;
        }
        let Some(next) = step.next() else {
            return;
        };
        self.go_to_onboarding_step(next, window, cx);
    }

    fn onboarding_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.onboarding_step else {
            return;
        };
        let Some(previous) = step.previous() else {
            return;
        };
        self.go_to_onboarding_step(previous, window, cx);
    }

    fn open_first_run_record(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.complete_first_run(cx);
        self.set_section(Section::Record, window, cx);
    }

    fn open_first_run_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.complete_first_run(cx);
        self.open_overlay(Overlay::ImportArchive, window, cx);
    }

    fn open_section(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::UpdatePrompt) {
            return;
        }
        if self.onboarding_step.is_some() {
            return;
        }
        if self.first_run_active() {
            if section == Section::Record {
                self.open_first_run_record(window, cx);
                return;
            }
            self.complete_first_run(cx);
        }
        self.set_section(section, window, cx);
    }

    fn open_import_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            return;
        }
        if self.first_run_active() {
            self.open_first_run_import(window, cx);
        } else {
            self.open_overlay(Overlay::ImportArchive, window, cx);
        }
    }

    fn open_overlay(&mut self, overlay: Overlay, window: &mut Window, cx: &mut Context<Self>) {
        if overlay != Overlay::UpdatePrompt && self.update_prompt_active() {
            return;
        }
        if let Some(current) = self.overlay {
            if current == overlay {
                return;
            }
            self.overlay_focus.pop();
        }
        self.overlay_focus.push(window.focused(cx));
        self.overlay = Some(overlay);
        match overlay {
            Overlay::Palette => {
                self.palette_selected = 0;
                self.palette_field
                    .update(cx, |field, cx| field.clear(window, cx));
                let handle = self.palette_field.read(cx).focus_handle();
                window.focus(&handle, cx);
            }
            Overlay::ImportArchive => {
                self.import_field
                    .update(cx, |field, cx| field.clear(window, cx));
                let handle = self.import_field.read(cx).focus_handle();
                window.focus(&handle, cx);
            }
            Overlay::Help
            | Overlay::Onboarding
            | Overlay::ConfirmDelete
            | Overlay::ExportArchive
            | Overlay::RemoveProfile
            | Overlay::QuitWarning
            | Overlay::PublishLap
            | Overlay::FetchLap
            | Overlay::ConfirmUnpublish
            | Overlay::ConfirmRemoveFetched
            | Overlay::AutoPublishPrompt
            | Overlay::UpdatePrompt
            | Overlay::PhoneTransfer
            | Overlay::ReceivedClip => {
                window.focus(&self.overlay_handle, cx);
            }
            Overlay::EditLap => {}
        }
        cx.notify();
    }

    pub(crate) fn open_paths(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = !paths.is_empty();
        let mut supported = Vec::new();
        let mut problem_notice: Option<(String, NoticeKind)> = None;
        for path in paths {
            match classify_path(path) {
                FileRoute::Archive(path) => supported.push(FileRoute::Archive(path)),
                FileRoute::ReplayVideo(path) => {
                    supported.push(FileRoute::ReplayVideo(path));
                }
                FileRoute::Unsupported(path) => {
                    let reason = if path.is_dir() {
                        "is a folder, not a file"
                    } else {
                        "unsupported file type"
                    };
                    problem_notice = Some((
                        format!("Cannot open {}: {reason}", path.display()),
                        NoticeKind::Error,
                    ));
                }
                FileRoute::Missing(path) => {
                    problem_notice = Some((
                        format!("Cannot open {}: file not found", path.display()),
                        NoticeKind::Error,
                    ));
                }
            }
        }
        let supported_count = supported.len();
        let mut opened_path = None;
        let mut missing_lap = false;
        for route in supported {
            match route {
                FileRoute::Archive(path) => {
                    if self.first_run_active() {
                        self.open_first_run_import(window, cx);
                    } else {
                        self.open_overlay(Overlay::ImportArchive, window, cx);
                    }
                    let text = path.to_string_lossy().into_owned();
                    self.import_field
                        .update(cx, |field, cx| field.set_text(&text, window, cx));
                    opened_path = Some(path);
                    break;
                }
                FileRoute::ReplayVideo(path) => match self.replay_target_lap(cx) {
                    Ok(Some(lap_id)) => {
                        self.start_replay_import_with_screen(&lap_id, path.clone(), cx);
                        opened_path = Some(path);
                        break;
                    }
                    Ok(None) => {
                        missing_lap = true;
                    }
                    Err(()) => {
                        opened_path = Some(path);
                        break;
                    }
                },
                FileRoute::Unsupported(_) | FileRoute::Missing(_) => {}
            }
        }
        if let Some(path) = &opened_path {
            if supported_count > 1 {
                let multiple = format!(
                    "Multiple files were provided. Opened only {}; open other files one at a time.",
                    path.display()
                );
                match problem_notice {
                    Some((problem, _)) => {
                        self.set_notice(format!("{problem} {multiple}"), NoticeKind::Error);
                    }
                    None => self.set_notice(multiple, NoticeKind::Info),
                }
            } else if let Some((text, kind)) = problem_notice {
                self.set_notice(text, kind);
            }
        } else if missing_lap {
            self.set_notice(
                "Select a lap before importing a replay clip",
                NoticeKind::Error,
            );
        } else if supported_count > 1 {
            self.set_notice(
                "Multiple files were provided. Open one file at a time.",
                NoticeKind::Info,
            );
        } else if let Some((text, kind)) = problem_notice {
            self.set_notice(text, kind);
        }
        if changed {
            cx.notify();
        }
    }

    pub(crate) fn handle_dropped_paths(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths = paths.paths().to_vec();
        self.open_paths(&paths, window, cx);
    }

    pub(crate) fn open_quit_warning(
        &mut self,
        kind: QuitWarningKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quit_warning = Some(kind);
        if self.overlay == Some(Overlay::QuitWarning) {
            window.focus(&self.overlay_handle, cx);
            cx.notify();
            return;
        }
        self.open_overlay(Overlay::QuitWarning, window, cx);
    }

    pub(crate) fn confirm_quit_warning(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.quit_warning else {
            return;
        };
        self.capture.stop();
        self.close_overlay(window, cx);
        match kind {
            QuitWarningKind::Quit => cx.quit(),
            QuitWarningKind::CloseWindow => {
                window.remove_window();
            }
        }
    }

    fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() {
            return;
        }
        if self.overlay == Some(Overlay::UpdatePrompt)
            && matches!(self.update_coordinator.status(), UpdateStatus::Installing)
        {
            return;
        }
        if self.overlay == Some(Overlay::AutoPublishPrompt) {
            self.settings.auto_publish_prompt_shown = true;
            self.settings.auto_publish_prompt_pending = false;
            let _ = self.settings.save(&self.settings_path);
        }
        if self.overlay == Some(Overlay::ReceivedClip) {
            if let Some(path) = self.received_clip.take() {
                let _ = std::fs::remove_file(path);
            }
            self.received_clip_lap_id = None;
        }
        let was_update_prompt = self.overlay == Some(Overlay::UpdatePrompt);
        self.community_clear_overlay_state();
        let _ = self.overlay.take();
        self.quit_warning = None;
        if was_update_prompt {
            match self.update_coordinator.status() {
                UpdateStatus::Available => self.update_coordinator.later(),
                UpdateStatus::Downloading { .. } => {
                    if let Some(handle) = self.update_download.take() {
                        handle.cancel();
                    }
                    self.update_install_plan = None;
                    self.update_coordinator.cancel_download();
                    self.set_notice("Update cancelled", NoticeKind::Info);
                }
                _ => {}
            }
        }
        if let Some(restore) = self.overlay_focus.pop().flatten() {
            window.focus(&restore, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
        if self.pending_delete.is_some() {
            self.pending_delete = None;
        }
        if self.pending_remove_psn.is_some() {
            self.pending_remove_psn = None;
        }
        if self.overlay.is_none() {
            self.edit_lap_id = None;
        }
        if self.overlay.is_none() && self.received_clip.is_some() {
            self.overlay = Some(Overlay::ReceivedClip);
            window.focus(&self.overlay_handle, cx);
        }
        cx.notify();
    }

    fn open_edit_lap(&mut self, lap_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_account_identity(cx);
        let Some(summary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .cloned()
        else {
            self.set_notice("Select a lap first", NoticeKind::Error);
            cx.notify();
            return;
        };
        if summary.origin == LapOrigin::Fetched {
            self.set_notice("Fetched laps are read-only", NoticeKind::Info);
            cx.notify();
            return;
        }
        let Some(record) = self.store.load(lap_id) else {
            self.set_notice("Could not read lap metadata", NoticeKind::Error);
            cx.notify();
            return;
        };
        self.overlay_focus.push(window.focused(cx));
        self.edit_lap_id = Some(lap_id.to_owned());
        self.edit_tyre = record.tyre;
        self.edit_tcs = record.tcs;
        self.edit_brake_balance = record.brake_balance;
        self.edit_event_kind = record
            .event
            .as_ref()
            .map_or(EventKind::Daily, |event| event.kind);
        self.edit_original_event = record.event.clone();
        let created_at_ms = parse_rfc3339_ms(&record.captured_at).unwrap_or(0);
        self.edit_event_suggestions = event_suggestions(
            &self.store,
            record.car_code,
            &record.track_label,
            created_at_ms,
            record.lap_count,
            record.tyre,
            &self.catalog,
            &self.event_cache_store,
        )
        .into_iter()
        .map(|suggestion| suggestion.event)
        .collect();
        self.edit_event_suggestion_index = None;
        self.edit_driver_suggestions = self
            .profile_book
            .profiles_sorted()
            .into_iter()
            .map(|profile| profile.psn_id)
            .collect();
        self.edit_driver_suggestion_index = None;
        self.reencode_progress = 0.0;
        self.reencode_result = None;
        self.reencode_message = None;
        self.reencode_lap_id = None;
        self.edit_track_field.update(cx, |field, cx| {
            field.set_text(&record.track_label, window, cx)
        });
        self.edit_driver_field.update(cx, |field, cx| {
            field.set_text(record.driver_psn_id.as_deref().unwrap_or(""), window, cx)
        });
        self.edit_event_field.update(cx, |field, cx| {
            field.set_text(
                record
                    .event
                    .as_ref()
                    .map_or("", |event| event.label.as_str()),
                window,
                cx,
            )
        });
        self.overlay = Some(Overlay::EditLap);
        let handle = self.edit_track_field.read(cx).focus_handle();
        window.focus(&handle, cx);
        cx.notify();
    }

    fn commit_edit_lap(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(lap_id) = self.edit_lap_id.clone() else {
            return false;
        };
        let Some(summary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .cloned()
        else {
            return false;
        };
        if summary.origin == LapOrigin::Fetched {
            self.set_notice("Fetched laps are read-only", NoticeKind::Info);
            cx.notify();
            return false;
        }
        let track = self.edit_track_field.read(cx).content().trim().to_owned();
        let driver = self.edit_driver_field.read(cx).content().trim().to_owned();
        let event_label = self.edit_event_field.read(cx).content().trim().to_owned();
        let kind = self.edit_event_kind;
        let original = self.edit_original_event.clone();
        let selected = self
            .edit_event_suggestion_index
            .and_then(|index| self.edit_event_suggestions.get(index))
            .cloned();
        let event = if event_label.is_empty() {
            None
        } else if let Some(cached) =
            selected.filter(|cached| cached.label == event_label && cached.kind == kind)
        {
            Some(cached.to_tag(false))
        } else if original
            .as_ref()
            .is_some_and(|existing| existing.label == event_label && existing.kind == kind)
        {
            original.clone()
        } else {
            let id = original
                .as_ref()
                .filter(|existing| existing.id.starts_with("manual-"))
                .map(|existing| existing.id.clone())
                .unwrap_or_else(|| {
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |duration| duration.as_millis());
                    format!("manual-{stamp}")
                });
            Some(EventTag {
                id,
                kind,
                label: event_label,
                series: None,
                round: None,
                car_class: None,
                auto: false,
                start_ms: None,
                end_ms: None,
            })
        };
        let tyre = self.edit_tyre;
        let tcs = self.edit_tcs;
        let brake = self.edit_brake_balance;
        let result = self.store.update_metadata(&lap_id, |record| {
            record.track_label = track;
            record.driver_psn_id = (!driver.is_empty()).then_some(driver);
            record.event = event.clone();
            record.tyre = tyre;
            record.tcs = tcs;
            record.brake_balance = brake;
        });
        match result {
            Ok(Some(record)) => {
                self.edit_original_event = record.event.clone();
                if let Some(player) = self.player.as_mut()
                    && player.lap_id == lap_id
                {
                    player.update_record(record);
                }
                self.refresh_library();
                self.set_notice("Lap details saved", NoticeKind::Success);
                cx.notify();
                true
            }
            Ok(None) => {
                self.set_notice("Lap no longer exists", NoticeKind::Error);
                cx.notify();
                false
            }
            Err(error) => {
                self.set_notice(
                    format!("Could not save lap details: {error}"),
                    NoticeKind::Error,
                );
                cx.notify();
                false
            }
        }
    }

    fn cycle_edit_tyre(&mut self, cx: &mut Context<Self>) {
        self.edit_tyre = match self.edit_tyre {
            None => Some(TyreCompound::ALL[0]),
            Some(current) => {
                let index = TyreCompound::ALL
                    .iter()
                    .position(|compound| *compound == current)
                    .unwrap_or(0);
                TyreCompound::ALL.get(index + 1).copied()
            }
        };
        cx.notify();
    }

    fn cycle_edit_tcs(&mut self, cx: &mut Context<Self>) {
        self.edit_tcs = match self.edit_tcs {
            None => Some(0),
            Some(value) if value < 5 => Some(value + 1),
            Some(_) => None,
        };
        cx.notify();
    }

    fn cycle_edit_brake(&mut self, cx: &mut Context<Self>) {
        self.edit_brake_balance = match self.edit_brake_balance {
            None => Some(-5),
            Some(value) if value < 5 => Some(value + 1),
            Some(_) => None,
        };
        cx.notify();
    }

    fn cycle_edit_event_kind(&mut self, cx: &mut Context<Self>) {
        self.edit_event_kind = match self.edit_event_kind {
            EventKind::Daily => EventKind::TimeTrial,
            EventKind::TimeTrial => EventKind::Championship,
            EventKind::Championship => EventKind::Daily,
        };
        cx.notify();
    }

    fn cycle_edit_event_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit_event_suggestions.is_empty() {
            return;
        }
        let next = match self.edit_event_suggestion_index {
            Some(index) => (index + 1) % self.edit_event_suggestions.len(),
            None => 0,
        };
        let suggestion = self.edit_event_suggestions[next].clone();
        self.edit_event_suggestion_index = Some(next);
        self.edit_event_kind = suggestion.kind;
        self.edit_event_field.update(cx, |field, cx| {
            field.set_text(&suggestion.label, window, cx)
        });
        cx.notify();
    }

    fn cycle_edit_driver_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit_driver_suggestions.is_empty() {
            return;
        }
        let next = match self.edit_driver_suggestion_index {
            Some(index) => (index + 1) % self.edit_driver_suggestions.len(),
            None => 0,
        };
        let suggestion = self.edit_driver_suggestions[next].clone();
        self.edit_driver_suggestion_index = Some(next);
        self.edit_driver_field
            .update(cx, |field, cx| field.set_text(&suggestion, window, cx));
        cx.notify();
    }

    fn start_edit_reencode(&mut self, cx: &mut Context<Self>) {
        let Some(lap_id) = self.edit_lap_id.clone() else {
            return;
        };
        if self.reencode_job.is_some() {
            self.set_notice("A re-encode is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        let has_replay = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .is_some_and(|summary| summary.has_replay);
        if !has_replay {
            self.set_notice("Attach a replay clip first", NoticeKind::Error);
            cx.notify();
            return;
        }
        self.reencode_lap_id = Some(lap_id.clone());
        self.reencode_progress = 0.0;
        self.reencode_result = None;
        self.reencode_message = None;
        self.reencode_job = Some(start_reencode(&self.paths.data_dir, &lap_id));
        cx.notify();
    }

    fn toggle_developer_tools(&mut self, cx: &mut Context<Self>) {
        if !self.settings.developer_tools {
            return;
        }
        self.settings.developer_tools = false;
        self.save_settings(cx);
    }

    fn tap_version(&mut self, cx: &mut Context<Self>) {
        if self.settings.developer_tools {
            self.set_notice("Developer tools are already enabled", NoticeKind::Info);
            cx.notify();
            return;
        }
        let now = Instant::now();
        if now.duration_since(self.version_taps_started) > Duration::from_secs(4) {
            self.version_taps = 0;
            self.version_taps_started = now;
        }
        self.version_taps += 1;
        if self.version_taps >= 7 {
            self.version_taps = 0;
            self.settings.developer_tools = true;
            self.save_settings(cx);
            self.set_notice("Developer tools enabled", NoticeKind::Success);
        } else if self.version_taps >= 4 {
            let remaining = 7 - self.version_taps;
            self.set_notice(
                format!(
                    "{remaining} more {} to unlock developer tools",
                    if remaining == 1 { "tap" } else { "taps" }
                ),
                NoticeKind::Info,
            );
        }
        cx.notify();
    }

    fn open_export_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            return;
        }
        self.export_selected = self
            .library
            .iter()
            .filter(|summary| summary.origin != LapOrigin::Fetched)
            .map(|summary| summary.lap_id.clone())
            .collect();
        self.export_selected_index = 0;
        self.open_overlay(Overlay::ExportArchive, window, cx);
    }

    fn toggle_export_lap(&mut self, lap_id: &str, cx: &mut Context<Self>) {
        if self.export_selected.contains(lap_id) {
            self.export_selected.remove(lap_id);
        } else {
            self.export_selected.insert(lap_id.to_owned());
        }
        cx.notify();
    }

    fn move_export_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self
            .library
            .iter()
            .filter(|summary| summary.origin != LapOrigin::Fetched)
            .count();
        if count == 0 {
            return;
        }
        let current = self.export_selected_index.min(count - 1) as isize;
        self.export_selected_index = (current + delta).rem_euclid(count as isize) as usize;
        cx.notify();
    }

    fn select_all_export_laps(&mut self, cx: &mut Context<Self>) {
        self.export_selected = self
            .library
            .iter()
            .filter(|summary| summary.origin != LapOrigin::Fetched)
            .map(|summary| summary.lap_id.clone())
            .collect();
        cx.notify();
    }

    fn clear_export_selection(&mut self, cx: &mut Context<Self>) {
        self.export_selected.clear();
        cx.notify();
    }

    fn start_export_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.export_task.is_some() {
            self.set_notice("A library export is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        let mut ids: Vec<String> = self
            .library
            .iter()
            .filter(|summary| {
                summary.origin != LapOrigin::Fetched
                    && self.export_selected.contains(&summary.lap_id)
            })
            .map(|summary| summary.lap_id.clone())
            .collect();
        if ids.is_empty() {
            self.set_notice("Select at least one lap to export", NoticeKind::Error);
            cx.notify();
            return;
        }
        ids.sort();
        let profile_json = self.profile_book.export_json();
        let receiver = cx.prompt_for_new_path(&self.paths.data_dir, Some("lapcraft-library.zip"));
        let root = self.paths.data_dir.clone();
        let (sender, task) = std::sync::mpsc::channel();
        self.export_task = Some(task);
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            let outcome = match result {
                Ok(Ok(Some(mut path))) => {
                    if path.extension().is_none() {
                        path.set_extension("zip");
                    }
                    let exported_at = time::OffsetDateTime::now_utc()
                        .format(&time::format_description::well_known::Rfc3339)
                        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned());
                    std::thread::spawn(move || {
                        let result =
                            export_archive(&root, &ids, &exported_at, profile_json.as_deref())
                                .map_err(|error| format!("Export failed: {error}"))
                                .and_then(|(bytes, report)| {
                                    std::fs::write(&path, bytes)
                                        .map_err(|error| format!("Could not write export: {error}"))
                                        .map(|_| (report.laps, report.bytes, path))
                                });
                        let _ = sender.send(result);
                    });
                    None
                }
                Ok(Ok(None)) => Some("Library export cancelled".to_owned()),
                Ok(Err(error)) => Some(format!("Could not open the save dialog: {error}")),
                Err(_) => None,
            };
            if let Some(message) = outcome {
                this.update_in(cx, |app, _window, cx| {
                    app.export_task = None;
                    app.set_notice(message, NoticeKind::Info);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn export_lap_csv(&mut self, lap_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self.store.load(lap_id) else {
            self.set_notice("Could not read lap metadata", NoticeKind::Error);
            cx.notify();
            return;
        };
        let samples = self.store.read_samples(lap_id).unwrap_or_default();
        if samples.is_empty() {
            self.set_notice("No telemetry samples to export", NoticeKind::Error);
            cx.notify();
            return;
        }
        let suggested = format!(
            "{}-{}.csv",
            record.track_label.replace(' ', "-"),
            record.captured_at
        );
        let receiver = cx.prompt_for_new_path(&self.paths.data_dir, Some(&suggested));
        let lap_id = lap_id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            let outcome = match result {
                Ok(Ok(Some(mut path))) => {
                    if path.extension().is_none() {
                        path.set_extension("csv");
                    }
                    match std::fs::write(&path, export_csv(&samples)) {
                        Ok(()) => Ok(format!("Exported telemetry to {}", path.display())),
                        Err(error) => Err(format!("Could not write CSV: {error}")),
                    }
                }
                Ok(Ok(None)) => {
                    let _ = lap_id;
                    Err("CSV export cancelled".to_owned())
                }
                Ok(Err(error)) => Err(format!("Could not open the save dialog: {error}")),
                Err(_) => return,
            };
            this.update_in(cx, |app, _window, cx| {
                match outcome {
                    Ok(message) => app.set_notice(message, NoticeKind::Success),
                    Err(message) => app.set_notice(message, NoticeKind::Info),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn submit_import_path(&mut self, path_text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let raw = path_text.trim().trim_matches('"').trim_matches('\'');
        if raw.is_empty() {
            self.set_notice("Enter the path to a library backup .zip", NoticeKind::Error);
            cx.notify();
            return;
        }
        let path = expand_home(raw);
        if !path.is_file() {
            self.set_notice(
                format!("Backup not found: {}", path.display()),
                NoticeKind::Error,
            );
            cx.notify();
            return;
        }
        if self.import_task.is_some() {
            self.set_notice("A backup import is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        let root = self.paths.data_dir.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = std::fs::read(&path)
                .map_err(|error| format!("Could not read backup: {error}"))
                .and_then(|bytes| {
                    import_archive(&root, &bytes).map_err(|error| format!("Import failed: {error}"))
                });
            let _ = sender.send(result);
        });
        self.import_task = Some(receiver);
        self.overlay = None;
        self.overlay_focus.pop();
        window.focus(&self.focus_handle, cx);
        self.set_notice("Importing library backup…", NoticeKind::Info);
        cx.notify();
    }

    fn capture_config(&self) -> Option<CaptureConfig> {
        capture_config_from_settings(
            &self.settings,
            &self.paths.data_dir,
            self.catalog.clone(),
            self.profile_book.owner().map(|profile| profile.psn_id),
        )
    }

    fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        self.toggle_connection_with(start_capture, cx);
    }

    fn toggle_connection_with(
        &mut self,
        start: impl FnOnce(CaptureConfig) -> Result<CaptureHandle, String>,
        cx: &mut Context<Self>,
    ) {
        if self.capture.is_running() {
            self.capture.stop();
            self.set_notice("Disconnected from PS5", NoticeKind::Info);
            cx.notify();
            return;
        }
        let Some(config) = self.capture_config() else {
            self.set_notice(PS5_ADDRESS_NOTICE, NoticeKind::Error);
            cx.notify();
            return;
        };
        match self.capture.start_with(config, start) {
            Ok(()) => {
                self.set_notice(
                    format!("Listening for GT7 telemetry from {}", self.settings.ps5_ip),
                    NoticeKind::Info,
                );
            }
            Err(error) => {
                self.set_notice(error, NoticeKind::Error);
            }
        }
        cx.notify();
    }

    fn request_capture(&mut self, cx: &mut Context<Self>) {
        if !self.capture.is_running() {
            self.set_notice("Connect to the PS5 first", NoticeKind::Error);
            cx.notify();
            return;
        }
        if self.capture.snapshot().capture_state == lapcraft_domain::CaptureState::Capturing {
            if let Err(error) = self.capture.cancel_capture() {
                self.set_notice(error, NoticeKind::Error);
            } else {
                self.set_notice("Capture cancelled", NoticeKind::Info);
            }
        } else if let Err(error) = self.capture.request_capture() {
            self.set_notice(error, NoticeKind::Error);
        }
        cx.notify();
    }

    fn save_ps5(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.ps5_field.read(cx).content().to_owned();
        if self.settings.set_ps5_ip(&raw) {
            let normalized = self.settings.ps5_ip.clone();
            self.ps5_field
                .update(cx, |field, cx| field.set_text(&normalized, window, cx));
            if let Err(error) = self.settings.save(&self.settings_path) {
                self.set_notice(
                    format!("Could not save settings: {error}"),
                    NoticeKind::Error,
                );
            } else {
                self.after_settings_saved(cx);
                self.set_notice(
                    format!("PS5 address saved: {normalized}"),
                    NoticeKind::Success,
                );
            }
        } else {
            self.set_notice(
                "Enter a valid IPv4 address, for example 192.168.1.50",
                NoticeKind::Error,
            );
        }
        cx.notify();
    }

    fn clear_ps5(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.ps5_ip.clear();
        self.ps5_field
            .update(cx, |field, cx| field.clear(window, cx));
        self.save_settings(cx);
        self.set_notice("PS5 address cleared", NoticeKind::Info);
        cx.notify();
    }

    fn toggle_units(&mut self, cx: &mut Context<Self>) {
        self.settings.imperial_units = !self.settings.imperial_units;
        self.save_settings(cx);
        self.set_notice(
            if self.settings.imperial_units {
                "Units: imperial"
            } else {
                "Units: metric"
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn toggle_hud(&mut self, cx: &mut Context<Self>) {
        self.settings.telemetry_hud = !self.settings.telemetry_hud;
        self.save_settings(cx);
        self.set_notice(
            if self.settings.telemetry_hud {
                "Telemetry HUD on"
            } else {
                "Telemetry HUD off"
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn settings_active(&self) -> bool {
        self.section == Section::Settings
            && self.overlay.is_none()
            && self.player.is_none()
            && self.compare.is_none()
            && self.replay_screen.is_none()
    }

    fn has_gridstats_key(&self) -> bool {
        self.gridstats_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
    }

    fn event_region_folder(&self) -> i32 {
        let owner_country = self
            .profile_book
            .owner()
            .and_then(|profile| profile.country_code);
        self.device_country_code
            .as_deref()
            .and_then(polyphony_region_folder_for_country)
            .or_else(|| {
                owner_country
                    .as_deref()
                    .and_then(polyphony_region_folder_for_country)
            })
            .unwrap_or(2)
    }

    fn event_cache_stale(&self, now_ms: i64) -> bool {
        self.event_cache_store.is_gridstats_stale(now_ms)
            || self
                .event_cache_store
                .is_polyphony_stale(now_ms, self.event_region_folder())
    }

    fn maybe_start_stale_event_refresh(&mut self, cx: &mut Context<Self>) {
        if !self.settings.event_tags
            || self.event_refresh_task.is_some()
            || !self.event_cache_stale(current_time_ms())
        {
            return;
        }
        self.start_event_refresh(false, cx);
    }

    fn start_event_refresh(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.event_refresh_task.is_some() {
            if force {
                self.set_notice("An event refresh is already running", NoticeKind::Info);
                cx.notify();
            }
            return;
        }
        let transport = self.transport.clone();
        let cache_store = EventCacheStore::new(&self.paths.cache_dir);
        let store = LapStore::new(self.paths.data_dir.clone());
        let settings = self.settings.clone();
        let api_key = self.gridstats_key.clone();
        let owner = self.profile_book.owner_psn.clone();
        let folder = self.event_region_folder();
        let now_ms = current_time_ms();
        let waiting_for_key = self.settings.event_tags
            && self.event_cache_store.is_gridstats_stale(now_ms)
            && !self.has_gridstats_key();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = refresh_events(
                transport.as_ref(),
                &cache_store,
                &store,
                &settings,
                api_key.as_deref(),
                owner.as_deref(),
                now_ms,
                force,
                folder,
            );
            let _ = sender.send(result);
        });
        self.event_refresh_task = Some(receiver);
        self.event_refresh_waiting_for_key = waiting_for_key;
        if force {
            self.event_status = Some("Refreshing events…".to_owned());
        }
        cx.notify();
    }

    fn poll_event_refresh_task(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(task) = self.event_refresh_task.as_ref() else {
            return false;
        };
        match task.try_recv() {
            Ok(result) => {
                self.event_refresh_task = None;
                self.handle_event_refresh_result(result, cx);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.event_refresh_task = None;
                self.event_status = Some("Event refresh stopped unexpectedly".to_owned());
                self.set_notice("Event refresh stopped unexpectedly", NoticeKind::Error);
                true
            }
        }
    }

    fn handle_event_refresh_result(&mut self, result: RefreshResult, cx: &mut Context<Self>) {
        self.event_cache = self.event_cache_store.load();
        self.refresh_library();
        let mut written = Vec::new();
        if result.polyphony_written {
            written.push(format!("CDN {}", result.polyphony_count));
        }
        if result.grid_stats_written {
            written.push(format!("GridStats {}", result.grid_stats_count));
        }
        let mut status = if written.is_empty() {
            "Nothing refreshed".to_owned()
        } else {
            format!(
                "Updated · {} events ({})",
                self.event_cache.events.len(),
                written.join(", ")
            )
        };
        if !result.errors.is_empty() {
            status.push_str(" · ");
            status.push_str(&result.errors.join("; "));
        }
        self.event_status = Some(status.clone());
        if result.errors.is_empty() {
            self.set_notice(status, NoticeKind::Success);
        } else {
            self.set_notice(status, NoticeKind::Error);
        }
        if self.event_refresh_waiting_for_key {
            self.event_refresh_waiting_for_key = false;
            if self.has_gridstats_key() && self.settings.event_tags {
                self.maybe_start_stale_event_refresh(cx);
            }
        }
        self.refresh_diagnostics();
        cx.notify();
    }

    fn start_next_secret_op(&mut self) {
        if self.secret_task.is_some() || self.secret_queue.is_empty() {
            return;
        }
        let operation = self.secret_queue.remove(0);
        let prior_store_may_hold_key = self.credential_store_may_hold_key;
        let secrets = self.secrets.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let outcome = match operation {
                SecretOperation::Load { generation } => SecretOutcome::Loaded {
                    generation,
                    result: secrets.get(GRIDSTATS_API_KEY),
                },
                SecretOperation::Save(value) => {
                    let result = secrets.set(GRIDSTATS_API_KEY, &value);
                    SecretOutcome::Saved {
                        value,
                        prior_store_may_hold_key,
                        result,
                    }
                }
                SecretOperation::Delete => {
                    SecretOutcome::Deleted(secrets.delete(GRIDSTATS_API_KEY))
                }
            };
            let _ = sender.send(outcome);
        });
        self.secret_task = Some(receiver);
    }

    fn poll_secret_task(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(task) = self.secret_task.as_ref() else {
            return false;
        };
        let outcome = match task.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => None,
        };
        self.secret_task = None;
        match outcome {
            Some(outcome) => self.handle_secret_outcome(outcome, cx),
            None => {
                self.key_status = Some("Credential storage stopped unexpectedly".to_owned());
                self.set_notice("Credential storage stopped unexpectedly", NoticeKind::Error);
            }
        }
        self.start_next_secret_op();
        self.refresh_diagnostics();
        cx.notify();
        true
    }

    fn handle_secret_outcome(&mut self, outcome: SecretOutcome, cx: &mut Context<Self>) {
        match outcome {
            SecretOutcome::Loaded { generation, result } => {
                if generation != self.secret_generation {
                    if matches!(result, Ok(None)) {
                        self.credential_store_may_hold_key = false;
                    } else if matches!(result, Ok(Some(_))) {
                        self.credential_store_may_hold_key = true;
                    }
                    return;
                }
                match result {
                    Ok(Some(key)) => {
                        if self.gridstats_key.is_none() {
                            self.gridstats_key = Some(key);
                        }
                        self.credential_store_may_hold_key = true;
                        self.gridstats_key_session_only = false;
                        self.key_storage_available = true;
                        self.maybe_start_stale_event_refresh(cx);
                    }
                    Ok(None) => {
                        self.credential_store_may_hold_key = false;
                        self.gridstats_key_session_only = false;
                        self.key_storage_available = true;
                    }
                    Err(SecretError::Unavailable(_)) => {
                        self.credential_store_may_hold_key = false;
                        self.gridstats_key_session_only = false;
                        self.key_storage_available = false;
                        self.key_status = Some(
                            "System credential storage is unavailable. Keys are kept for this session only."
                                .to_owned(),
                        );
                    }
                    Err(SecretError::Failed(message)) => {
                        self.credential_store_may_hold_key = false;
                        self.gridstats_key_session_only = false;
                        self.key_storage_available = false;
                        self.key_status =
                            Some(format!("Could not load the GridStats API key: {message}"));
                    }
                }
            }
            SecretOutcome::Saved {
                value,
                prior_store_may_hold_key,
                result,
            } => {
                self.secret_pending_saves = self.secret_pending_saves.saturating_sub(1);
                let current = self.gridstats_key.as_deref() == Some(value.as_str());
                match result {
                    Ok(()) => {
                        self.credential_store_may_hold_key = true;
                        if current {
                            self.gridstats_key_session_only = false;
                            self.key_storage_available = true;
                            self.key_status =
                                Some("Saved to the system credential store.".to_owned());
                            self.set_notice("GridStats API key saved", NoticeKind::Success);
                        }
                    }
                    Err(SecretError::Unavailable(_)) => {
                        self.credential_store_may_hold_key = prior_store_may_hold_key;
                        if current {
                            self.gridstats_key_session_only = true;
                            self.key_storage_available = false;
                            self.key_status = Some(SESSION_ONLY_NOTICE.to_owned());
                            self.set_notice(SESSION_ONLY_NOTICE, NoticeKind::Info);
                        }
                    }
                    Err(SecretError::Failed(message)) => {
                        self.credential_store_may_hold_key = prior_store_may_hold_key;
                        if current {
                            self.gridstats_key_session_only = true;
                            self.key_storage_available = false;
                            let text = format!(
                                "Saved for this session. System credential storage failed: {message}"
                            );
                            self.key_status = Some(text.clone());
                            self.set_notice(text, NoticeKind::Info);
                        }
                    }
                }
            }
            SecretOutcome::Deleted(Ok(())) => {
                self.credential_store_may_hold_key = false;
                self.gridstats_key_session_only = false;
                self.key_status = Some("Cleared".to_owned());
                self.set_notice("GridStats API key cleared", NoticeKind::Info);
            }
            SecretOutcome::Deleted(Err(error)) => {
                if matches!(error, SecretError::Unavailable(_))
                    && !self.credential_store_may_hold_key
                    && self.gridstats_key_session_only
                {
                    self.gridstats_key_session_only = false;
                    self.key_status = Some("Cleared".to_owned());
                    self.set_notice("GridStats API key cleared", NoticeKind::Info);
                    return;
                }
                if matches!(error, SecretError::Unavailable(_)) {
                    self.key_storage_available = false;
                }
                let text = format!("Could not clear the GridStats API key: {error}");
                self.key_status = Some(text.clone());
                self.set_notice(text, NoticeKind::Error);
            }
        }
    }

    fn save_gridstats_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.gridstats_field.read(cx).content().trim().to_owned();
        self.gridstats_field
            .update(cx, |field, cx| field.clear(window, cx));
        if raw.is_empty() {
            self.clear_gridstats_key(window, cx);
            return;
        }
        self.secret_generation += 1;
        self.secret_pending_saves += 1;
        self.gridstats_key = Some(raw.clone());
        self.gridstats_key_session_only = false;
        self.key_status = None;
        self.secret_queue.push(SecretOperation::Save(raw));
        self.start_next_secret_op();
        cx.notify();
    }

    fn clear_gridstats_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.gridstats_field
            .update(cx, |field, cx| field.clear(window, cx));
        self.secret_generation += 1;
        self.gridstats_key = None;
        self.key_status = None;
        let needs_delete = self.credential_store_may_hold_key || self.secret_pending_saves > 0;
        if needs_delete {
            self.secret_queue.push(SecretOperation::Delete);
            self.start_next_secret_op();
        } else {
            self.gridstats_key_session_only = false;
            self.key_status = Some("Cleared".to_owned());
            self.set_notice("GridStats API key cleared", NoticeKind::Info);
        }
        cx.notify();
    }

    fn save_profile_book(&mut self) -> Result<(), String> {
        self.profile_store
            .save_book(&self.profile_book)
            .map_err(|error| format!("Could not save driver profiles: {error}"))
    }

    fn save_owner_psn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.owner_field.read(cx).content().trim().to_owned();
        if target.is_empty() {
            self.set_notice("Enter a PSN ID.", NoticeKind::Error);
            cx.notify();
            return;
        }
        if target.chars().count() > 32 {
            self.set_notice("PSN IDs are at most 32 characters.", NoticeKind::Error);
            cx.notify();
            return;
        }
        let profile = self
            .profile_book
            .profile(&target)
            .cloned()
            .unwrap_or_else(|| DriverProfile {
                psn_id: target.clone(),
                nickname: target.clone(),
                country_code: None,
                dr: None,
                sr: None,
                fetched_at_ms: None,
                not_found: false,
            });
        self.profile_book.set_owner(profile);
        let normalized = self
            .profile_book
            .owner_psn
            .clone()
            .unwrap_or_else(|| target.clone());
        self.owner_field
            .update(cx, |field, cx| field.set_text(&normalized, window, cx));
        let result = self.save_profile_book();
        self.refresh_diagnostics();
        match result {
            Ok(()) => self.set_notice(
                format!("Owner PSN saved: {normalized}"),
                NoticeKind::Success,
            ),
            Err(error) => self.set_notice(error, NoticeKind::Error),
        }
        cx.notify();
    }

    fn clear_owner_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.owner_field
            .update(cx, |field, cx| field.clear(window, cx));
        let Some(owner) = self.profile_book.owner_psn.clone() else {
            self.set_notice("No owner PSN set", NoticeKind::Info);
            cx.notify();
            return;
        };
        self.profile_book.remove(&owner);
        let result = self.save_profile_book();
        self.refresh_diagnostics();
        match result {
            Ok(()) => self.set_notice(format!("Owner profile removed: {owner}"), NoticeKind::Info),
            Err(error) => self.set_notice(error, NoticeKind::Error),
        }
        cx.notify();
    }

    fn refresh_owner_profile(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = self
            .profile_book
            .owner_psn
            .as_deref()
            .map(str::trim)
            .filter(|psn| !psn.is_empty())
            .map(str::to_owned)
        else {
            self.set_notice("Set an owner PSN ID first", NoticeKind::Error);
            cx.notify();
            return;
        };
        self.start_profile_fetch(ProfileFetchKind::Owner, vec![owner], cx);
    }

    fn stale_profile_psns(&self) -> Vec<String> {
        let psns: Vec<String> = self
            .library
            .iter()
            .filter_map(|summary| summary.driver_psn_id.clone())
            .collect();
        stale_driver_psns(
            &self.profile_book,
            &psns,
            current_time_ms(),
            self.has_gridstats_key(),
        )
    }

    fn stale_profile_count(&self) -> usize {
        self.stale_profile_psns().len()
    }

    fn refresh_stale_profiles(&mut self, cx: &mut Context<Self>) {
        let targets = self.stale_profile_psns();
        if targets.is_empty() {
            self.profile_status = Some("No profiles need refresh".to_owned());
            self.set_notice("No profiles need refresh", NoticeKind::Info);
            cx.notify();
            return;
        }
        self.start_profile_fetch(ProfileFetchKind::Stale, targets, cx);
    }

    fn refresh_single_profile(&mut self, psn: &str, cx: &mut Context<Self>) {
        let target = psn.trim();
        if target.is_empty() {
            return;
        }
        self.start_profile_fetch(ProfileFetchKind::Single, vec![target.to_owned()], cx);
    }

    fn selected_saved_profile(&self) -> Option<DriverProfile> {
        let profiles = self.profile_book.profiles_sorted();
        if profiles.is_empty() {
            return None;
        }
        let index = self.profile_selected.min(profiles.len() - 1);
        profiles.into_iter().nth(index)
    }

    fn cycle_saved_profile(&mut self, delta: isize, cx: &mut Context<Self>) {
        let profiles = self.profile_book.profiles_sorted();
        if profiles.is_empty() {
            self.profile_selected = 0;
            self.set_notice("No saved profiles", NoticeKind::Info);
            cx.notify();
            return;
        }
        let current = self.profile_selected.min(profiles.len() - 1) as isize;
        self.profile_selected = (current + delta).rem_euclid(profiles.len() as isize) as usize;
        let psn = profiles[self.profile_selected].psn_id.clone();
        self.set_notice(format!("Selected profile {psn}"), NoticeKind::Info);
        cx.notify();
    }

    fn refresh_selected_saved_profile(&mut self, cx: &mut Context<Self>) {
        let Some(profile) = self.selected_saved_profile() else {
            self.set_notice("No saved profiles", NoticeKind::Info);
            cx.notify();
            return;
        };
        self.refresh_single_profile(&profile.psn_id, cx);
    }

    fn request_remove_selected_saved_profile(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.selected_saved_profile() else {
            self.set_notice("No saved profiles", NoticeKind::Info);
            cx.notify();
            return;
        };
        self.request_remove_profile(&profile.psn_id, window, cx);
    }

    fn start_profile_fetch(
        &mut self,
        kind: ProfileFetchKind,
        targets: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if self.profile_task.is_some() {
            self.set_notice("A profile refresh is already running", NoticeKind::Info);
            cx.notify();
            return;
        }
        let transport = self.transport.clone();
        let api_key = self.gridstats_key.clone();
        let mut book = self.profile_book.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let client = GridStatsClient::new(transport, api_key);
            let results = refresh_profiles(&mut book, &client, &targets);
            let _ = sender.send(ProfileFetchOutcome { kind, results });
        });
        self.profile_task = Some(receiver);
        self.profile_status = Some("Refreshing profiles…".to_owned());
        cx.notify();
    }

    fn poll_profile_task(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(task) = self.profile_task.as_ref() else {
            return false;
        };
        match task.try_recv() {
            Ok(outcome) => {
                self.profile_task = None;
                self.handle_profile_outcome(outcome, cx);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.profile_task = None;
                self.profile_status = Some("Profile refresh stopped unexpectedly".to_owned());
                self.set_notice("Profile refresh stopped unexpectedly", NoticeKind::Error);
                cx.notify();
                true
            }
        }
    }

    fn handle_profile_outcome(&mut self, outcome: ProfileFetchOutcome, cx: &mut Context<Self>) {
        let total = outcome.results.len();
        let mut successes = 0usize;
        let mut failures = Vec::new();
        let mut owner_profile = None;
        let mut owner_psn = None;
        for (psn, result) in outcome.results {
            match result {
                Ok(profile) => {
                    if outcome.kind == ProfileFetchKind::Owner {
                        owner_psn = Some(profile.psn_id.clone());
                        owner_profile = Some(profile.clone());
                    }
                    self.profile_book.save(profile);
                    successes += 1;
                }
                Err(error) => failures.push(format!("{psn}: {error}")),
            }
        }
        if let Some(profile) = owner_profile {
            self.profile_book.set_owner(profile);
        }
        let mut save_error = None;
        if successes > 0
            && let Err(error) = self.save_profile_book()
        {
            save_error = Some(error);
        }
        if let Some(error) = save_error {
            self.profile_status = Some(error.clone());
            self.set_notice(error, NoticeKind::Error);
            cx.notify();
            return;
        }
        if outcome.kind == ProfileFetchKind::Owner {
            if let Some(psn) = owner_psn {
                self.profile_status = Some(format!("Profile updated for {psn}"));
                self.set_notice(format!("Owner profile updated: {psn}"), NoticeKind::Success);
            } else {
                let text = failures.join("; ");
                self.profile_status = Some(text.clone());
                self.set_notice(text, NoticeKind::Error);
            }
        } else if failures.is_empty() {
            let text = if successes == 1 {
                "Refreshed 1 profile".to_owned()
            } else {
                format!("Refreshed {successes} profiles")
            };
            self.profile_status = Some(text.clone());
            self.set_notice(text, NoticeKind::Success);
        } else {
            let text = format!(
                "Refreshed {successes} of {total} profiles · {}",
                failures.join("; ")
            );
            self.profile_status = Some(text.clone());
            self.set_notice(text, NoticeKind::Error);
        }
        self.refresh_diagnostics();
        cx.notify();
    }

    fn request_remove_profile(&mut self, psn: &str, window: &mut Window, cx: &mut Context<Self>) {
        let target = psn.trim();
        if target.is_empty() {
            return;
        }
        self.pending_remove_psn = Some(target.to_owned());
        self.open_overlay(Overlay::RemoveProfile, window, cx);
    }

    fn remove_profile(&mut self, psn: &str, window: &mut Window, cx: &mut Context<Self>) {
        let target = psn.trim();
        if target.is_empty() {
            return;
        }
        let was_owner = self
            .profile_book
            .owner_psn
            .as_deref()
            .is_some_and(|owner| owner.eq_ignore_ascii_case(target));
        self.profile_book.remove(target);
        if was_owner {
            self.owner_field
                .update(cx, |field, cx| field.clear(window, cx));
        }
        let count = self.profile_book.profiles.len();
        if count == 0 {
            self.profile_selected = 0;
        } else if self.profile_selected >= count {
            self.profile_selected = count - 1;
        }
        let result = self.save_profile_book();
        self.profile_status = Some(format!("Removed cached profile for {target}"));
        self.refresh_diagnostics();
        match result {
            Ok(()) => self.set_notice(
                format!("Removed cached profile for {target}"),
                NoticeKind::Info,
            ),
            Err(error) => self.set_notice(error, NoticeKind::Error),
        }
        cx.notify();
    }

    fn confirm_remove_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(psn) = self.pending_remove_psn.take() else {
            return;
        };
        self.close_overlay(window, cx);
        self.remove_profile(&psn, window, cx);
    }

    fn set_default_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.settings.default_playback_speed = speed;
        self.save_settings(cx);
        self.set_notice(
            format!("Default playback speed {}", speed_label(speed)),
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn cycle_default_speed(&mut self, cx: &mut Context<Self>) {
        let current = self.settings.default_playback_speed;
        let index = DEFAULT_PLAYBACK_SPEEDS
            .iter()
            .position(|speed| (speed - current).abs() < 0.01)
            .unwrap_or(1);
        let next = DEFAULT_PLAYBACK_SPEEDS[(index + 1) % DEFAULT_PLAYBACK_SPEEDS.len()];
        self.set_default_speed(next, cx);
    }

    fn set_chart_window(&mut self, seconds: i32, cx: &mut Context<Self>) {
        self.settings.chart_window_seconds = seconds.clamp(2, 10);
        self.save_settings(cx);
        self.set_notice(
            format!("Chart window ±{}s", self.settings.chart_window_seconds),
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn cycle_chart_window(&mut self, cx: &mut Context<Self>) {
        let current = self.settings.chart_window_seconds;
        let index = CHART_WINDOW_OPTIONS
            .iter()
            .position(|seconds| *seconds == current)
            .unwrap_or(2);
        let next = CHART_WINDOW_OPTIONS[(index + 1) % CHART_WINDOW_OPTIONS.len()];
        self.set_chart_window(next, cx);
    }

    fn toggle_open_edit_after_capture(&mut self, cx: &mut Context<Self>) {
        self.settings.open_edit_after_capture = !self.settings.open_edit_after_capture;
        self.save_settings(cx);
        self.set_notice(
            if self.settings.open_edit_after_capture {
                "Open lap details after capture on"
            } else {
                "Open lap details after capture off"
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn has_desktop_settings(&self) -> bool {
        self.hide_from_dock_supported
    }

    fn palette_command_unavailable(&self, command: PaletteCommand) -> Option<&'static str> {
        match command {
            PaletteCommand::ToggleHideFromDock if !self.hide_from_dock_supported => {
                Some("Unavailable on this platform")
            }
            PaletteCommand::CheckForUpdates if self.update_unavailable_reason().is_some() => {
                Some(match self.update_environment.build.channel {
                    BuildChannel::Preview => "Unavailable in preview build",
                    BuildChannel::Stable => "Unavailable in stable build",
                })
            }
            _ => None,
        }
    }

    fn toggle_hide_from_dock(&mut self, cx: &mut Context<Self>) {
        if !self.hide_from_dock_supported {
            self.set_notice(
                "Hide from Dock is unavailable on this platform",
                NoticeKind::Info,
            );
            cx.notify();
            return;
        }
        let next = !self.settings.hide_from_dock;
        self.settings.hide_from_dock = next;
        if !self.save_settings(cx) {
            self.settings.hide_from_dock = !next;
            cx.notify();
            return;
        }
        self.activation.set(next);
        if !next {
            cx.activate(true);
        }
        self.set_notice(
            if next {
                "Hide from Dock on"
            } else {
                "Hide from Dock off"
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn set_library_grouping(&mut self, grouping: LibraryGrouping, cx: &mut Context<Self>) {
        self.settings.library_grouping = grouping;
        self.save_settings(cx);
        self.set_notice(
            match self.settings.library_grouping {
                LibraryGrouping::Event => "Library grouped by event",
                LibraryGrouping::Track => "Library grouped by track",
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn cycle_library_grouping(&mut self, cx: &mut Context<Self>) {
        let next = match self.settings.library_grouping {
            LibraryGrouping::Event => LibraryGrouping::Track,
            LibraryGrouping::Track => LibraryGrouping::Event,
        };
        self.set_library_grouping(next, cx);
    }

    fn toggle_event_tags(&mut self, cx: &mut Context<Self>) {
        self.settings.event_tags = !self.settings.event_tags;
        self.save_settings(cx);
        if self.settings.event_tags {
            self.set_notice("Event tags on", NoticeKind::Info);
            self.maybe_start_stale_event_refresh(cx);
        } else {
            self.set_notice("Event tags off", NoticeKind::Info);
        }
        cx.notify();
    }

    fn refresh_events_manual(&mut self, cx: &mut Context<Self>) {
        self.start_event_refresh(true, cx);
    }

    fn toggle_analytics_internal(&mut self, cx: &mut Context<Self>) {
        if !self.settings.developer_tools {
            self.set_notice(
                "Tap Version 7 times in Settings to unlock developer tools",
                NoticeKind::Info,
            );
            cx.notify();
            return;
        }
        let next = !self.settings.analytics_internal.unwrap_or(false);
        self.analytics.set_internal(&mut self.settings, next);
        self.save_settings(cx);
        self.refresh_diagnostics();
        self.set_notice(
            if next {
                "Analytics internal on"
            } else {
                "Analytics internal off"
            },
            NoticeKind::Info,
        );
        cx.notify();
    }

    fn refresh_diagnostics(&mut self) {
        let key_state = if self.has_gridstats_key() {
            "stored"
        } else {
            "not set"
        };
        let storage = if self.key_storage_available {
            "available"
        } else {
            "unavailable, session only"
        };
        let signed_in = if self.community_signed_in() {
            "signed in"
        } else {
            "not signed in"
        };
        let build = BuildInfo::current();
        self.diagnostics = format!(
            "LapCraft diagnostics\nVersion: {}\nChannel: {}\nData folder: {}\nLaps: {}\nEvents cached: {}\nEvents last updated: {}\nSaved profiles: {}\nGridStats key: {key_state}\nCredential storage: {storage}\nEvent tags: {}\nAccount: {signed_in}\nSettings sync: {}\nUsage analytics: {}\nAnalytics internal: {}\n",
            build.version,
            build.channel,
            self.paths.data_dir.display(),
            self.library.len(),
            self.event_cache.events.len(),
            format_event_timestamp(self.event_cache.last_fetched_at_ms()),
            self.profile_book.profiles.len(),
            if self.settings.event_tags {
                "on"
            } else {
                "off"
            },
            if self.settings.sync_settings {
                "on"
            } else {
                "off"
            },
            if self.settings.analytics_enabled {
                "on"
            } else {
                "off"
            },
            if self.settings.analytics_internal.unwrap_or(false) {
                "on"
            } else {
                "off"
            }
        );
    }

    fn copy_diagnostics(&mut self, cx: &mut Context<Self>) {
        self.refresh_diagnostics();
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.diagnostics.clone()));
        self.set_notice("Diagnostics copied", NoticeKind::Success);
        cx.notify();
    }

    fn update_unavailable_reason(&self) -> Option<UpdateUnavailableReason> {
        update_unavailable_reason(&self.update_environment.build)
    }

    fn update_now_ms(&self) -> i64 {
        (self.update_environment.now_ms)()
    }

    fn update_prompt_active(&self) -> bool {
        matches!(
            self.update_coordinator.status(),
            UpdateStatus::Available | UpdateStatus::Downloading { .. } | UpdateStatus::Installing
        )
    }

    fn maybe_start_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.update_coordinator.status().is_busy() {
            if manual {
                self.set_notice("An update is already in progress", NoticeKind::Info);
                cx.notify();
            }
            return;
        }
        if !manual && self.update_coordinator.offer().is_some() {
            return;
        }
        if let Some(reason) = self.update_unavailable_reason() {
            if manual {
                self.set_notice(
                    reason.message(self.update_environment.build.channel),
                    NoticeKind::Info,
                );
                cx.notify();
            }
            return;
        }
        let now_ms = self.update_now_ms();
        if !manual && !update_check_due(self.settings.update_last_checked_ms, now_ms) {
            return;
        }
        if !self.update_coordinator.begin_check(manual) {
            return;
        }
        let build = self.update_environment.build;
        let transport = self.update_environment.transport.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = fetch_and_verify_update(
                transport.as_ref(),
                build.update_feed_url,
                build.public_key_b64,
                build.channel,
                build.version,
            )
            .map(Some)
            .or_else(|error| match error {
                UpdateFeedError::Rejected(UpdateError::NotNewer { .. }) => Ok(None),
                error => Err(error.to_string()),
            });
            let _ = sender.send(UpdateCheckMessage { manual, result });
        });
        self.update_check_task = Some(receiver);
        cx.notify();
    }

    fn check_for_updates_manual(&mut self, cx: &mut Context<Self>) {
        self.maybe_start_update_check(true, cx);
    }

    fn close_overlay_if_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::UpdatePrompt) {
            self.close_overlay(window, cx);
        }
    }

    fn later_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_coordinator.later();
        self.close_overlay_if_update(window, cx);
        cx.notify();
    }

    fn accept_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.update_coordinator.status(), UpdateStatus::Available) {
            return;
        }
        let Some(update) = self.update_coordinator.offer().cloned() else {
            return;
        };
        let staging_root = update_staging_root(&self.paths);
        let plan = match (self.update_environment.resolve_plan)(&staging_root) {
            Ok(plan) => plan,
            Err(error) => {
                let message = error.to_string();
                self.update_coordinator.fail_offer(message.clone());
                self.close_overlay_if_update(window, cx);
                self.set_notice(
                    format!("Could not install update: {message}"),
                    NoticeKind::Error,
                );
                cx.notify();
                return;
            }
        };
        if let InstallPlan::PackageManagerOwned { manager } = plan {
            self.update_coordinator
                .finish_package_manager(manager.clone());
            self.close_overlay_if_update(window, cx);
            let channel = self.update_environment.build.channel;
            self.set_notice(
                format!("Updates for this {channel} build come from {manager}"),
                NoticeKind::Info,
            );
            cx.notify();
            return;
        }
        if let Err(error) = clear_staged_update(&plan) {
            let message = error.to_string();
            self.update_coordinator.fail_offer(message.clone());
            self.close_overlay_if_update(window, cx);
            self.set_notice(
                format!("Could not prepare update install: {message}"),
                NoticeKind::Error,
            );
            cx.notify();
            return;
        }
        if !self.update_coordinator.begin_download() {
            return;
        }
        self.update_install_plan = Some(plan);
        let destination = update_download_path(&staging_root, &update);
        let transport = self.update_environment.transport.clone();
        self.update_download = Some(start_update_download(transport, update, destination));
        cx.notify();
    }

    fn cancel_update_download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.update_download.take() {
            handle.cancel();
        }
        self.update_install_plan = None;
        self.update_coordinator.cancel_download();
        self.close_overlay_if_update(window, cx);
        self.set_notice("Update cancelled", NoticeKind::Info);
        cx.notify();
    }

    fn poll_update_tasks(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        if let Some(task) = self.update_check_task.as_ref() {
            match task.try_recv() {
                Ok(message) => {
                    self.update_check_task = None;
                    changed = true;
                    self.handle_update_check_result(message, cx);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.update_check_task = None;
                    changed = true;
                    let manual = matches!(
                        self.update_coordinator.status(),
                        UpdateStatus::Checking { manual: true }
                    );
                    self.handle_update_check_result(
                        UpdateCheckMessage {
                            manual,
                            result: Err("Update check stopped unexpectedly".to_owned()),
                        },
                        cx,
                    );
                }
            }
        }
        let mut download_events = Vec::new();
        if let Some(handle) = self.update_download.as_ref() {
            while let Some(event) = handle.try_recv() {
                let finished = matches!(event, UpdateDownloadEvent::Finished(_));
                download_events.push(event);
                if finished {
                    break;
                }
            }
        }
        for event in download_events {
            changed = true;
            match event {
                UpdateDownloadEvent::Progress(progress) => {
                    self.update_coordinator
                        .update_download_progress(progress.downloaded, progress.total);
                }
                UpdateDownloadEvent::Finished(result) => {
                    self.update_download = None;
                    match result {
                        Ok(downloaded) => {
                            self.start_update_install(downloaded, window, cx);
                        }
                        Err(UpdateDownloadError::Cancelled) => {
                            self.update_install_plan = None;
                            self.update_coordinator.cancel_download();
                            self.close_overlay_if_update(window, cx);
                            self.set_notice("Update cancelled", NoticeKind::Info);
                        }
                        Err(error) => {
                            let message = error.to_string();
                            self.update_install_plan = None;
                            self.update_coordinator.fail_download(message.clone());
                            self.close_overlay_if_update(window, cx);
                            self.set_notice(
                                format!("Could not download update: {message}"),
                                NoticeKind::Error,
                            );
                        }
                    }
                }
            }
        }
        if let Some(task) = self.update_install_task.as_ref() {
            match task.try_recv() {
                Ok(result) => {
                    self.update_install_task = None;
                    changed = true;
                    self.handle_update_install_result(result, window, cx);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.update_install_task = None;
                    changed = true;
                    self.handle_update_install_result(
                        Err("Update installer stopped unexpectedly".to_owned()),
                        window,
                        cx,
                    );
                }
            }
        }
        if self.overlay.is_none()
            && matches!(self.update_coordinator.status(), UpdateStatus::Available)
        {
            self.open_overlay(Overlay::UpdatePrompt, window, cx);
            changed = true;
        }
        changed
    }

    fn handle_update_check_result(&mut self, message: UpdateCheckMessage, cx: &mut Context<Self>) {
        let now_ms = self.update_now_ms();
        self.settings.update_last_checked_ms = now_ms;
        let save_error = self.settings.save(&self.settings_path).err();
        let completion = self.update_coordinator.finish_check(message.result);
        match completion {
            UpdateCheckCompletion::UpToDate => {
                if message.manual {
                    self.set_notice("LapCraft is up to date", NoticeKind::Info);
                }
            }
            UpdateCheckCompletion::Available(_) => {}
            UpdateCheckCompletion::Failed { manual, message } => {
                if manual {
                    self.set_notice(
                        format!("Could not check for updates: {message}"),
                        NoticeKind::Error,
                    );
                }
            }
        }
        if message.manual
            && let Some(error) = save_error
        {
            self.set_notice(
                format!("Could not save settings: {error}"),
                NoticeKind::Error,
            );
        }
        self.refresh_diagnostics();
        cx.notify();
    }

    fn start_update_install(
        &mut self,
        downloaded: lapcraft_platform::DownloadedUpdate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(update) = self.update_coordinator.offer().cloned() else {
            return;
        };
        let Some(plan) = self.update_install_plan.take() else {
            let message = "Update install plan is missing".to_owned();
            self.update_coordinator.fail_download(message.clone());
            self.close_overlay_if_update(window, cx);
            self.set_notice(
                format!("Could not install update: {message}"),
                NoticeKind::Error,
            );
            return;
        };
        if !self.update_coordinator.begin_install() {
            return;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = install_verified_update(&plan, &downloaded.path, &update)
                .map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        self.update_install_task = Some(receiver);
        cx.notify();
    }

    fn handle_update_install_result(
        &mut self,
        result: Result<InstallOutcome, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.update_install_plan = None;
        match result {
            Ok(InstallOutcome::Installed { relaunch, .. }) => {
                self.update_coordinator.finish_installed();
                self.close_overlay_if_update(window, cx);
                self.set_notice(
                    "Update installed. Restarting LapCraft.",
                    NoticeKind::Success,
                );
                self.send_shell_command(ShellCommand::Relaunch(relaunch));
            }
            Ok(InstallOutcome::PackageManagerOwned { manager }) => {
                self.update_coordinator
                    .finish_package_manager(manager.clone());
                self.close_overlay_if_update(window, cx);
                let channel = self.update_environment.build.channel;
                self.set_notice(
                    format!("Updates for this {channel} build come from {manager}"),
                    NoticeKind::Info,
                );
            }
            Err(message) => {
                self.update_coordinator.fail_install(message.clone());
                self.close_overlay_if_update(window, cx);
                self.set_notice(
                    format!("Could not install update: {message}"),
                    NoticeKind::Error,
                );
            }
        }
        cx.notify();
    }

    fn update_about_description(&self) -> String {
        let channel = self.update_environment.build.channel;
        if let Some(reason) = self.update_unavailable_reason() {
            return reason.message(channel);
        }
        match self.update_coordinator.status() {
            UpdateStatus::Idle | UpdateStatus::UpToDate => {
                let last_progress = self.settings.update_last_checked_ms;
                if last_progress > 0 {
                    format!(
                        "Check the {channel} channel for a newer version. Last checked {}.",
                        format_event_timestamp(last_progress)
                    )
                } else {
                    format!("Check the {channel} channel for a newer version.")
                }
            }
            UpdateStatus::Checking { .. } => {
                format!("Checking the {channel} channel for updates.")
            }
            UpdateStatus::Available => match self.update_coordinator.offer() {
                Some(update) => format!(
                    "Version {} is available on the {channel} channel.",
                    update.version
                ),
                None => format!("An update is available on the {channel} channel."),
            },
            UpdateStatus::Downloading { downloaded, total } => match total {
                Some(total) if *total > 0 => format!(
                    "Downloading update: {} of {}.",
                    format_bytes(*downloaded),
                    format_bytes(*total)
                ),
                _ => format!("Downloading update: {}.", format_bytes(*downloaded)),
            },
            UpdateStatus::Installing => {
                "Installing update. LapCraft restarts when installation finishes.".to_owned()
            }
            UpdateStatus::Installed { version } => {
                format!("Version {version} installed. Restart LapCraft to use it.")
            }
            UpdateStatus::PackageManagerOwned { manager, .. } => {
                format!("Updates for this {channel} build come from {manager}.")
            }
            UpdateStatus::Failed { message } => format!("Last update check failed: {message}."),
        }
    }

    fn update_about_pill(&self) -> (&'static str, u32) {
        if self.update_unavailable_reason().is_some() {
            return ("Unavailable", theme::MUTED);
        }
        match self.update_coordinator.status() {
            UpdateStatus::Idle | UpdateStatus::UpToDate => ("Check", theme::MINT),
            UpdateStatus::Checking { .. } => ("Checking", theme::MUTED),
            UpdateStatus::Available => ("Update available", theme::MINT),
            UpdateStatus::Downloading { .. } => ("Downloading", theme::MINT),
            UpdateStatus::Installing => ("Installing", theme::MUTED),
            UpdateStatus::Installed { .. } => ("Installed", theme::MINT),
            UpdateStatus::PackageManagerOwned { .. } => ("Package manager", theme::MUTED),
            UpdateStatus::Failed { .. } => ("Retry", theme::MUTED),
        }
    }

    fn open_import_from_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_import_overlay(window, cx);
    }

    fn open_export_from_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_export_archive(window, cx);
    }

    fn open_data_source(&mut self, url: &str, cx: &mut Context<Self>) {
        cx.open_url(url);
    }

    #[cfg(test)]
    fn set_test_transport(&mut self, transport: Arc<dyn HttpTransport>) {
        self.transport = transport;
    }

    #[cfg(test)]
    fn set_owner_field_text(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.owner_field
            .update(cx, |field, cx| field.set_text(value, window, cx));
    }

    #[cfg(test)]
    fn set_gridstats_field_text(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.gridstats_field
            .update(cx, |field, cx| field.set_text(value, window, cx));
    }

    #[cfg(test)]
    fn drive_tasks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.tick(window, cx);
            let pending = self.event_refresh_task.is_some()
                || self.profile_task.is_some()
                || self.secret_task.is_some()
                || !self.secret_queue.is_empty()
                || self.community_tasks_pending()
                || self.publish_runtime.is_busy()
                || self.update_check_task.is_some()
                || self.update_download.is_some()
                || self.update_install_task.is_some();
            if !pending || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.tick(window, cx);
    }

    fn run_palette_command(
        &mut self,
        command: PaletteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_overlay(window, cx);
        if community_ui::run_community_palette(self, command, window, cx) {
            return;
        }
        match command {
            PaletteCommand::GoLibrary => self.open_section(Section::Library, window, cx),
            PaletteCommand::GoRecord => self.open_section(Section::Record, window, cx),
            PaletteCommand::GoSettings => self.open_section(Section::Settings, window, cx),
            PaletteCommand::ImportBackup => {
                if self.first_run_active() {
                    self.open_first_run_import(window, cx);
                } else {
                    self.open_overlay(Overlay::ImportArchive, window, cx);
                }
            }
            PaletteCommand::Connect => {
                if !self.capture.is_running() {
                    self.toggle_connection(cx);
                } else {
                    self.set_notice("Already connected", NoticeKind::Info);
                }
            }
            PaletteCommand::Disconnect => {
                if self.capture.is_running() {
                    self.toggle_connection(cx);
                } else {
                    self.set_notice("Not connected", NoticeKind::Info);
                }
            }
            PaletteCommand::CaptureLap => self.request_capture(cx),
            PaletteCommand::CancelCapture => {
                if self.capture.is_running() {
                    let _ = self.capture.cancel_capture();
                    self.set_notice("Capture cancelled", NoticeKind::Info);
                }
            }
            PaletteCommand::OpenSelected => {
                if self.section == Section::Library && self.player.is_none() {
                    self.open_selected_lap(cx);
                    if self.overlay == Some(Overlay::Onboarding) {
                        window.focus(&self.overlay_handle, cx);
                    }
                } else if let Some(player) = self.player.as_ref() {
                    let _ = player;
                    self.set_notice("Already viewing a lap", NoticeKind::Info);
                }
            }
            PaletteCommand::DeleteSelected => {
                if self.player.is_some() {
                    let lap_id = self.player.as_ref().map(|player| player.lap_id.clone());
                    if let Some(lap_id) = lap_id {
                        self.pending_delete = Some(lap_id);
                        self.overlay_focus.push(None);
                        self.overlay = Some(Overlay::ConfirmDelete);
                        window.focus(&self.overlay_handle, cx);
                    }
                } else if self.section == Section::Library {
                    self.request_delete_selected(cx);
                }
            }
            PaletteCommand::CycleSort => self.cycle_sort(cx),
            PaletteCommand::FocusSearch => {
                if self.section != Section::Library {
                    self.open_section(Section::Library, window, cx);
                } else if self.first_run_active() {
                    self.complete_first_run(cx);
                }
                let handle = self.search_field.read(cx).focus_handle();
                window.focus(&handle, cx);
            }
            PaletteCommand::TogglePlay => {
                if let Some(player) = self.player.as_mut() {
                    player.toggle_play();
                    cx.notify();
                }
            }
            PaletteCommand::StepBack => self.step_player_step(-1, cx),
            PaletteCommand::StepForward => self.step_player_step(1, cx),
            PaletteCommand::BigStepBack => self.step_player(-1000, cx),
            PaletteCommand::BigStepForward => self.step_player(1000, cx),
            PaletteCommand::SeekStart => self.seek_player(0, cx),
            PaletteCommand::SeekEnd => {
                let duration = self
                    .player
                    .as_ref()
                    .map(|player| player.duration_ms)
                    .unwrap_or(0);
                self.seek_player(duration, cx);
            }
            PaletteCommand::CycleSpeed => self.cycle_speed(cx),
            PaletteCommand::ToggleLoop => self.toggle_loop(cx),
            PaletteCommand::PreviousBrake => self.seek_brake(-1, cx),
            PaletteCommand::NextBrake => self.seek_brake(1, cx),
            PaletteCommand::ToggleHeader => self.toggle_player_header(cx),
            PaletteCommand::ToggleGhost => self.toggle_player_ghost(cx),
            PaletteCommand::CycleRulerZoom => self.cycle_ruler_zoom(cx),
            PaletteCommand::ResetMapView => self.reset_map_view(cx),
            PaletteCommand::CompareLaps => {
                if self.section == Section::Library
                    && self.player.is_none()
                    && self.compare.is_none()
                {
                    self.toggle_compare_mode(cx);
                }
            }
            PaletteCommand::EditLap => {
                let lap_id = self
                    .player
                    .as_ref()
                    .map(|player| player.lap_id.clone())
                    .or_else(|| {
                        (self.section == Section::Library)
                            .then(|| self.require_library_selected(cx).map(|l| l.lap_id))
                            .flatten()
                    });
                if let Some(lap_id) = lap_id {
                    self.open_edit_lap(&lap_id, window, cx);
                } else {
                    self.set_notice("Select a lap first", NoticeKind::Error);
                    cx.notify();
                }
            }
            PaletteCommand::CycleEditEventSuggestion => {
                if self.overlay == Some(Overlay::EditLap) {
                    self.cycle_edit_event_suggestion(window, cx);
                }
            }
            PaletteCommand::CycleEditDriverSuggestion => {
                if self.overlay == Some(Overlay::EditLap) {
                    self.cycle_edit_driver_suggestion(window, cx);
                }
            }
            PaletteCommand::ExportLibrary => self.open_export_archive(window, cx),
            PaletteCommand::ExportCsv => {
                let lap_id = self
                    .player
                    .as_ref()
                    .map(|player| player.lap_id.clone())
                    .or_else(|| {
                        (self.section == Section::Library)
                            .then(|| self.require_library_selected(cx).map(|l| l.lap_id))
                            .flatten()
                    });
                if let Some(lap_id) = lap_id {
                    self.export_lap_csv(&lap_id, window, cx);
                } else {
                    self.set_notice("Select a lap first", NoticeKind::Error);
                    cx.notify();
                }
            }
            PaletteCommand::ToggleDeveloperTools => {
                if self.settings.developer_tools {
                    self.toggle_developer_tools(cx);
                } else {
                    self.set_notice(
                        "Tap Version 7 times in Settings to unlock developer tools",
                        NoticeKind::Info,
                    );
                    cx.notify();
                }
            }
            PaletteCommand::BackToLibrary => self.close_player(cx),
            PaletteCommand::ToggleUnits => self.toggle_units(cx),
            PaletteCommand::ToggleHud => self.toggle_hud(cx),
            PaletteCommand::SavePs5 => self.save_ps5(window, cx),
            PaletteCommand::ClearPs5 => self.clear_ps5(window, cx),
            PaletteCommand::ShowHelp => self.open_overlay(Overlay::Help, window, cx),
            PaletteCommand::ShowWelcomeTour => self.start_onboarding(window, cx),
            PaletteCommand::OpenReplay => self.palette_open_replay(window, cx),
            PaletteCommand::ResumeReplaySync => self.palette_resume_replay(cx),
            PaletteCommand::RemoveReplay => self.palette_remove_replay(window, cx),
            PaletteCommand::SaveReplayClip => self.save_replay_clip(cx),
            PaletteCommand::RetryHudSync => self.retry_hud_sync(cx),
            PaletteCommand::ManualReplayStart => self.start_manual_replay(cx),
            PaletteCommand::ReviewReplayFrames => self.open_replay_review(cx),
            PaletteCommand::ToggleReplayQuality => self.toggle_replay_quality(cx),
            PaletteCommand::CycleReplayPreset => self.cycle_replay_preset(cx),
            PaletteCommand::CycleReplayResolution => self.toggle_replay_resolution(cx),
            PaletteCommand::CycleReplayCodec => self.toggle_replay_codec(cx),
            PaletteCommand::CycleReplayKeyframes => self.cycle_replay_keyframes(cx),
            PaletteCommand::CycleReplayAudio => self.cycle_replay_audio(cx),
            PaletteCommand::DiscardPendingClip => self.request_discard_pending(cx),
            PaletteCommand::CycleDefaultPreset => self.cycle_default_replay_preset(cx),
            PaletteCommand::CycleDefaultResolution => self.cycle_default_replay_resolution(cx),
            PaletteCommand::CycleDefaultCodec => self.cycle_default_replay_codec(cx),
            PaletteCommand::CycleDefaultKeyframes => self.cycle_default_replay_keyframes(cx),
            PaletteCommand::CycleDefaultAudio => self.cycle_default_replay_audio(cx),
            PaletteCommand::ToggleEventTags => self.toggle_event_tags(cx),
            PaletteCommand::RefreshEvents => self.refresh_events_manual(cx),
            PaletteCommand::SaveOwnerPsn => self.save_owner_psn(window, cx),
            PaletteCommand::ClearOwnerProfile => self.clear_owner_profile(window, cx),
            PaletteCommand::RefreshOwnerProfile => self.refresh_owner_profile(cx),
            PaletteCommand::SaveGridStatsKey => self.save_gridstats_key(window, cx),
            PaletteCommand::ClearGridStatsKey => self.clear_gridstats_key(window, cx),
            PaletteCommand::RefreshStaleProfiles => self.refresh_stale_profiles(cx),
            PaletteCommand::SelectNextSavedProfile => self.cycle_saved_profile(1, cx),
            PaletteCommand::SelectPreviousSavedProfile => self.cycle_saved_profile(-1, cx),
            PaletteCommand::RefreshSelectedSavedProfile => self.refresh_selected_saved_profile(cx),
            PaletteCommand::RemoveSelectedSavedProfile => {
                self.request_remove_selected_saved_profile(window, cx)
            }
            PaletteCommand::CycleDefaultSpeed => self.cycle_default_speed(cx),
            PaletteCommand::CycleChartWindow => self.cycle_chart_window(cx),
            PaletteCommand::ToggleOpenEditAfterCapture => self.toggle_open_edit_after_capture(cx),
            PaletteCommand::ToggleHideFromDock => self.toggle_hide_from_dock(cx),
            PaletteCommand::CycleLibraryGrouping => self.cycle_library_grouping(cx),
            PaletteCommand::CopyDiagnostics => self.copy_diagnostics(cx),
            PaletteCommand::ImportArchivesFromSettings => {
                self.open_import_from_settings(window, cx)
            }
            PaletteCommand::ExportArchiveFromSettings => self.open_export_from_settings(window, cx),
            PaletteCommand::ToggleAnalyticsInternal => self.toggle_analytics_internal(cx),
            PaletteCommand::OpenGridStats => self.open_data_source(GRIDSTATS_URL, cx),
            PaletteCommand::OpenGranTurismo => self.open_data_source(GRAN_TURISMO_URL, cx),
            PaletteCommand::CheckForUpdates => self.check_for_updates_manual(cx),
            PaletteCommand::GoCommunity
            | PaletteCommand::CommunitySignIn
            | PaletteCommand::CommunitySignOut
            | PaletteCommand::CommunityToggleTab
            | PaletteCommand::CycleCommunityKind
            | PaletteCommand::CycleCommunitySort
            | PaletteCommand::RetryCommunity
            | PaletteCommand::LoadMoreCommunity
            | PaletteCommand::PublishLap
            | PaletteCommand::UploadReplay
            | PaletteCommand::UnpublishLap
            | PaletteCommand::DownloadReplay
            | PaletteCommand::RemoveFetchedLap
            | PaletteCommand::ToggleSettingsSync
            | PaletteCommand::ToggleAnalyticsConsent
            | PaletteCommand::ToggleAutoPublish
            | PaletteCommand::RetrySessionPersistence
            | PaletteCommand::CancelUpload
            | PaletteCommand::CancelDownload
            | PaletteCommand::ResendSignInCode
            | PaletteCommand::SyncSettingsNow
            | PaletteCommand::OpenCommunityLapInBrowser => {}
            PaletteCommand::Quit => self.send_shell_command(ShellCommand::QuitRequested),
        }
    }

    fn step_player(&mut self, delta_ms: i32, cx: &mut Context<Self>) {
        if let Some(compare) = self.compare.as_mut() {
            compare.primary.step_ms(delta_ms);
            compare.sync_reference();
            cx.notify();
        } else if let Some(player) = self.player.as_mut() {
            player.step_ms(delta_ms);
            cx.notify();
        }
    }

    fn step_player_step(&mut self, direction: i8, cx: &mut Context<Self>) {
        let has_replay = self
            .compare
            .as_ref()
            .map(|compare| compare.primary.replay.is_some())
            .or_else(|| self.player.as_ref().map(|player| player.replay.is_some()));
        if has_replay == Some(true) {
            self.step_frames(direction, cx);
        } else if has_replay == Some(false) {
            self.step_player(i32::from(direction) * 100, cx);
        }
    }

    fn step_frames(&mut self, delta: i8, cx: &mut Context<Self>) {
        if let Some(compare) = self.compare.as_mut() {
            if compare.primary.replay.is_some() {
                compare.primary.step_frames(delta);
                compare.sync_reference();
                cx.notify();
            }
        } else if let Some(player) = self.player.as_mut()
            && player.replay.is_some()
        {
            player.step_frames(delta);
            cx.notify();
        }
    }

    fn seek_player(&mut self, time_ms: i32, cx: &mut Context<Self>) {
        if let Some(compare) = self.compare.as_mut() {
            compare.primary.seek_telemetry(time_ms);
            compare.sync_reference();
            cx.notify();
        } else if let Some(player) = self.player.as_mut() {
            player.seek_telemetry(time_ms);
            cx.notify();
        }
    }

    fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        if let Some(compare) = self.compare.as_mut() {
            compare.primary.toggle_play();
            cx.notify();
        } else if let Some(player) = self.player.as_mut() {
            player.toggle_play();
            cx.notify();
        }
    }

    fn cycle_speed(&mut self, cx: &mut Context<Self>) {
        let player = self
            .compare
            .as_mut()
            .map(|compare| &mut compare.primary)
            .or(self.player.as_mut());
        if let Some(player) = player {
            let index = playback_speed_index(player.clock.speed);
            let speed = DEFAULT_PLAYBACK_SPEEDS[(index + 1) % DEFAULT_PLAYBACK_SPEEDS.len()];
            player.set_speed(speed);
            if let Some(compare) = self.compare.as_mut() {
                compare.sync_reference();
            }
            self.set_notice(
                format!("Playback speed {}", speed_label(speed)),
                NoticeKind::Info,
            );
            cx.notify();
        }
    }

    fn step_playback_speed(&mut self, direction: i8, cx: &mut Context<Self>) {
        let player = self
            .compare
            .as_mut()
            .map(|compare| &mut compare.primary)
            .or(self.player.as_mut());
        if let Some(player) = player {
            let index = playback_speed_index(player.clock.speed);
            let next = (index as i8 + direction).clamp(0, DEFAULT_PLAYBACK_SPEEDS.len() as i8 - 1)
                as usize;
            if next == index {
                return;
            }
            let speed = DEFAULT_PLAYBACK_SPEEDS[next];
            player.set_speed(speed);
            if let Some(compare) = self.compare.as_mut() {
                compare.sync_reference();
            }
            self.set_notice(
                format!("Playback speed {}", speed_label(speed)),
                NoticeKind::Info,
            );
            cx.notify();
        }
    }

    fn begin_ruler_drag(&mut self, x: f32) {
        let player = self
            .compare
            .as_mut()
            .map(|compare| &mut compare.primary)
            .or(self.player.as_mut());
        let Some(player) = player else {
            return;
        };
        let duration_ms = player.duration_ms.max(1);
        let start_ms = player.telemetry_ms();
        let zoom = player.ruler_zoom.min(2);
        let span_ms = (duration_ms >> zoom).max(1);
        self.ruler_drag = Some(RulerDragState {
            start_x: x,
            start_ms,
            duration_ms,
            span_ms,
            last_ms: start_ms,
            started: false,
        });
    }

    fn drag_ruler(&mut self, x: f32, width: f32, cx: &mut Context<Self>) {
        let Some(mut drag) = self.ruler_drag else {
            return;
        };
        let target = ruler_drag_target(
            drag.start_ms,
            x - drag.start_x,
            width,
            drag.span_ms,
            drag.duration_ms,
        );
        if !drag.started {
            let player = self
                .compare
                .as_mut()
                .map(|compare| &mut compare.primary)
                .or(self.player.as_mut());
            let Some(player) = player else {
                return;
            };
            player.pause();
            drag.started = true;
            self.ruler_drag = Some(drag);
            if target == drag.last_ms {
                cx.notify();
                return;
            }
        }
        if target == drag.last_ms {
            return;
        }
        drag.last_ms = target;
        self.ruler_drag = Some(drag);
        self.seek_player(target, cx);
        ruler_haptic_tick();
    }

    fn end_ruler_drag(&mut self) {
        self.ruler_drag = None;
    }

    fn toggle_compare_mode(&mut self, cx: &mut Context<Self>) {
        self.compare_mode = !self.compare_mode;
        self.compare_primary_id = None;
        self.library_selected = 0;
        self.refresh_library();
        cx.notify();
    }

    fn toggle_loop(&mut self, cx: &mut Context<Self>) {
        let player = self
            .compare
            .as_mut()
            .map(|compare| &mut compare.primary)
            .or(self.player.as_mut());
        if let Some(player) = player {
            player.toggle_loop();
            let looping = player.looping;
            self.set_notice(
                if looping { "Loop on" } else { "Loop off" },
                NoticeKind::Info,
            );
            cx.notify();
        }
    }

    fn seek_brake(&mut self, direction: i8, cx: &mut Context<Self>) {
        let player = self
            .compare
            .as_mut()
            .map(|compare| &mut compare.primary)
            .or(self.player.as_mut());
        let Some(player) = player else {
            return;
        };
        let cursor = player.telemetry_ms();
        let target = if direction > 0 {
            player
                .events
                .iter()
                .filter(|event| event.kind == LapEventType::Brake)
                .map(|event| event.time_ms)
                .find(|time| *time > cursor + 200)
        } else {
            player
                .events
                .iter()
                .filter(|event| event.kind == LapEventType::Brake)
                .map(|event| event.time_ms)
                .rev()
                .find(|time| *time < cursor - 200)
        };
        if let Some(target) = target {
            player.pause();
            player.seek_telemetry(target);
            if let Some(compare) = self.compare.as_mut() {
                compare.sync_reference();
            }
            cx.notify();
        }
    }

    fn toggle_player_header(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = self.player.as_mut() {
            player.header_expanded = !player.header_expanded;
            cx.notify();
        }
    }

    fn toggle_player_ghost(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = self.player.as_mut() {
            player.show_ghost = !player.show_ghost;
            cx.notify();
        }
    }

    fn cycle_ruler_zoom(&mut self, cx: &mut Context<Self>) {
        let player = self
            .compare
            .as_mut()
            .map(|compare| &mut compare.primary)
            .or(self.player.as_mut());
        if let Some(player) = player {
            player.ruler_zoom = (player.ruler_zoom + 1) % 3;
            cx.notify();
        }
    }

    fn reset_map_view(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = self.player.as_mut() {
            player.map_follow = false;
            cx.notify();
        }
    }

    fn on_select_library(
        &mut self,
        _: &SelectLibrary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_section(Section::Library, window, cx);
    }

    fn on_select_record(&mut self, _: &SelectRecord, window: &mut Window, cx: &mut Context<Self>) {
        self.open_section(Section::Record, window, cx);
    }

    fn on_select_settings(
        &mut self,
        _: &SelectSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_section(Section::Settings, window, cx);
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::Palette) {
            return;
        }
        if self.overlay == Some(Overlay::Onboarding) {
            match self.onboarding_step {
                Some(OnboardingStep::OpenLap) => {
                    self.open_overlay(Overlay::Palette, window, cx);
                }
                Some(OnboardingStep::CommandPalette) => {
                    self.finish_onboarding_to_palette(window, cx);
                }
                _ => {}
            }
            return;
        }
        self.open_overlay(Overlay::Palette, window, cx);
    }

    fn on_open_palette(&mut self, _: &OpenPalette, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(window, cx);
    }

    fn on_open_help(&mut self, _: &OpenHelp, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::Help) || self.onboarding_step.is_some() {
            return;
        }
        self.open_overlay(Overlay::Help, window, cx);
    }

    fn on_close_top(&mut self, _: &CloseTop, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::Onboarding) {
            self.skip_onboarding(window, cx);
            return;
        }
        if self.overlay == Some(Overlay::ReceivedClip) {
            self.discard_received_clip(window, cx);
            return;
        }
        if self.overlay == Some(Overlay::Palette) && self.onboarding_step.is_some() {
            self.close_overlay(window, cx);
            self.overlay = Some(Overlay::Onboarding);
            window.focus(&self.overlay_handle, cx);
            cx.notify();
            return;
        }
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
            return;
        }
        if self.replay_screen.is_some() {
            self.close_replay_top(cx);
            return;
        }
        if self.compare.is_some() {
            self.close_compare(cx);
            return;
        }
        if self.player.is_some() {
            self.close_player(cx);
            return;
        }
        if self.compare_mode {
            self.compare_mode = false;
            self.compare_primary_id = None;
            cx.notify();
            return;
        }
        if self.capture.snapshot().capture_state == lapcraft_domain::CaptureState::Capturing
            && self.capture.is_running()
        {
            let _ = self.capture.cancel_capture();
            self.set_notice("Capture cancelled", NoticeKind::Info);
            cx.notify();
            return;
        }
        window.focus(&self.focus_handle, cx);
    }

    fn on_focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn on_focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }

    fn on_primary(&mut self, _: &Primary, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::Onboarding) {
            match self.onboarding_step {
                Some(OnboardingStep::OpenLap) | Some(OnboardingStep::ComparePick) => {
                    self.open_selected_lap(cx);
                }
                Some(OnboardingStep::CommandPalette) => {
                    self.finish_onboarding_to_palette(window, cx);
                }
                Some(OnboardingStep::Player) => {}
                Some(_) => self.onboarding_next(window, cx),
                None => {}
            }
            return;
        }
        if self.overlay == Some(Overlay::QuitWarning) {
            self.confirm_quit_warning(window, cx);
            return;
        }
        if self.overlay == Some(Overlay::ConfirmDelete) {
            self.confirm_delete(cx);
            return;
        }
        if self.overlay == Some(Overlay::RemoveProfile) {
            self.confirm_remove_profile(window, cx);
            return;
        }
        if self.overlay == Some(Overlay::EditLap) {
            self.commit_edit_lap(cx);
            return;
        }
        if self.overlay == Some(Overlay::ExportArchive) {
            let lap_id = self
                .library
                .iter()
                .filter(|summary| summary.origin != LapOrigin::Fetched)
                .nth(self.export_selected_index)
                .map(|summary| summary.lap_id.clone());
            if let Some(lap_id) = lap_id {
                self.toggle_export_lap(&lap_id, cx);
            }
            return;
        }
        if self.overlay == Some(Overlay::AutoPublishPrompt) {
            self.settings.auto_publish = true;
            self.settings.auto_publish_prompt_shown = true;
            self.settings.auto_publish_prompt_pending = false;
            self.save_settings(cx);
            self.close_overlay(window, cx);
            self.set_notice("Auto-publish on for laps you own", NoticeKind::Info);
            cx.notify();
            return;
        }
        if matches!(
            self.overlay,
            Some(Overlay::PublishLap)
                | Some(Overlay::FetchLap)
                | Some(Overlay::ConfirmUnpublish)
                | Some(Overlay::ConfirmRemoveFetched)
        ) {
            self.community_overlay_primary(window, cx);
            return;
        }
        if self.overlay == Some(Overlay::UpdatePrompt) {
            if matches!(self.update_coordinator.status(), UpdateStatus::Available) {
                self.accept_update(window, cx);
            }
            return;
        }
        if self.overlay == Some(Overlay::ReceivedClip) {
            if let Some(lap_id) = self.received_clip_lap_id.clone() {
                self.attach_received_clip(&lap_id, window, cx);
            }
            return;
        }
        if self.overlay.is_some() {
            return;
        }
        if self.replay_screen.is_some() {
            self.on_replay_primary(cx);
            return;
        }
        if self.compare.is_some() {
            if let Some(compare) = self.compare.as_mut() {
                compare.primary.toggle_play();
                cx.notify();
            }
            return;
        }
        if self.player.is_some() {
            if let Some(player) = self.player.as_mut() {
                player.toggle_play();
                cx.notify();
            }
            return;
        }
        match self.section {
            Section::Library => {
                if self.first_run_active() {
                    self.open_first_run_record(window, cx);
                } else {
                    self.open_selected_lap(cx);
                }
            }
            Section::Community => {
                if self.community_signed_in() {
                    self.primary_community_row(window, cx);
                } else {
                    self.open_account_focus(window, cx);
                }
            }
            Section::Record => {
                if !self.capture.is_running() {
                    self.toggle_connection(cx);
                } else {
                    self.request_capture(cx);
                }
            }
            Section::Settings => self.save_ps5(window, cx),
        }
    }

    fn on_text_primary(&mut self, _: &TextPrimary, window: &mut Window, cx: &mut Context<Self>) {
        match self.overlay {
            Some(Overlay::Palette) => {
                let query = self.palette_field.read(cx).content().to_owned();
                let commands = filter_palette(&query);
                if commands.is_empty() {
                    return;
                }
                let command = commands[self.palette_selected.min(commands.len() - 1)];
                self.run_palette_command(command, window, cx);
            }
            Some(Overlay::ImportArchive) => {
                let path = self.import_field.read(cx).content().to_owned();
                self.submit_import_path(&path, window, cx);
            }
            Some(Overlay::EditLap) => {
                self.commit_edit_lap(cx);
            }
            None => match self.section {
                Section::Settings => {
                    if self
                        .community_email_field
                        .read(cx)
                        .focus_handle()
                        .is_focused(window)
                        || self
                            .community_code_field
                            .read(cx)
                            .focus_handle()
                            .is_focused(window)
                    {
                        self.submit_auth_primary(cx);
                    } else if self.owner_field.read(cx).focus_handle().is_focused(window) {
                        self.save_owner_psn(window, cx);
                    } else if self
                        .gridstats_field
                        .read(cx)
                        .focus_handle()
                        .is_focused(window)
                    {
                        self.save_gridstats_key(window, cx);
                    } else {
                        self.save_ps5(window, cx);
                    }
                }
                Section::Community => {
                    if self.community_signed_in() {
                        self.start_community_browse(true, cx);
                    } else {
                        self.submit_auth_primary(cx);
                    }
                }
                Section::Library => self.open_selected_lap(cx),
                Section::Record => {}
            },
            _ => {}
        }
    }

    fn on_text_nav_prev(
        &mut self,
        _: &TextNavigatePrev,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::Palette) {
            let query = self.palette_field.read(cx).content().to_owned();
            let count = filter_palette(&query).len();
            if count > 0 {
                self.palette_selected = (self.palette_selected + count - 1) % count;
                cx.notify();
            }
        }
    }

    fn on_text_nav_next(
        &mut self,
        _: &TextNavigateNext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::Palette) {
            let query = self.palette_field.read(cx).content().to_owned();
            let count = filter_palette(&query).len();
            if count > 0 {
                self.palette_selected = (self.palette_selected + 1) % count;
                cx.notify();
            }
        }
    }

    fn on_library_up(&mut self, _: &LibraryUp, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::ExportArchive) {
            self.move_export_selection(-1, cx);
        } else if self.section == Section::Community {
            self.move_community_selection(-1, cx);
        } else {
            self.move_library_selection(-1, cx);
        }
    }

    fn on_library_down(&mut self, _: &LibraryDown, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::ExportArchive) {
            self.move_export_selection(1, cx);
        } else if self.section == Section::Community {
            self.move_community_selection(1, cx);
        } else {
            self.move_library_selection(1, cx);
        }
    }

    fn on_cycle_sort(&mut self, _: &CycleSort, _window: &mut Window, cx: &mut Context<Self>) {
        if self.section == Section::Community && self.player.is_none() && self.overlay.is_none() {
            self.cycle_community_sort(cx);
        } else if self.section == Section::Library
            && self.player.is_none()
            && self.overlay.is_none()
        {
            self.cycle_sort(cx);
        }
    }

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() && self.overlay.is_none() {
            if self.section == Section::Library {
                let handle = self.search_field.read(cx).focus_handle();
                window.focus(&handle, cx);
            } else if self.section == Section::Community
                && self.community_signed_in()
                && self.community.tab == community_ui::CommunityTab::Browse
            {
                let handle = self.community_search_field.read(cx).focus_handle();
                window.focus(&handle, cx);
            }
        }
    }

    fn on_request_delete(
        &mut self,
        _: &RequestDelete,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.replay_screen.is_some() {
            self.request_discard_pending(cx);
            return;
        }
        if self.overlay.is_none() && self.player.is_none() && self.section == Section::Library {
            self.request_delete_selected(cx);
        }
    }

    fn on_import_backup(&mut self, _: &ImportBackup, window: &mut Window, cx: &mut Context<Self>) {
        self.open_import_overlay(window, cx);
    }

    fn on_back_to_library(
        &mut self,
        _: &BackToLibrary,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.replay_screen.is_some() {
            self.close_replay_top(cx);
            return;
        }
        if self.compare.is_some() && self.overlay.is_none() {
            self.close_compare(cx);
            return;
        }
        if self.player.is_some() && self.overlay.is_none() {
            self.close_player(cx);
        }
    }

    fn on_toggle_play(&mut self, _: &TogglePlay, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::ExportArchive) {
            let lap_id = self
                .library
                .iter()
                .filter(|summary| summary.origin != LapOrigin::Fetched)
                .nth(self.export_selected_index)
                .map(|summary| summary.lap_id.clone());
            if let Some(lap_id) = lap_id {
                self.toggle_export_lap(&lap_id, cx);
            }
            return;
        }
        if self.overlay.is_some() {
            return;
        }
        if let Some(compare) = self.compare.as_mut() {
            compare.primary.toggle_play();
            cx.notify();
        } else if let Some(player) = self.player.as_mut() {
            player.toggle_play();
            cx.notify();
        }
    }

    fn on_step_back(&mut self, _: &StepBack, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::Onboarding) {
            self.onboarding_back(window, cx);
            return;
        }
        if self.overlay.is_none() {
            if self.replay_screen.is_some() {
                self.replay_step(-1, cx);
            } else {
                self.step_player_step(-1, cx);
            }
        }
    }

    fn on_step_forward(&mut self, _: &StepForward, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::Onboarding) {
            self.onboarding_next(window, cx);
            return;
        }
        if self.overlay.is_none() {
            if self.replay_screen.is_some() {
                self.replay_step(1, cx);
            } else {
                self.step_player_step(1, cx);
            }
        }
    }

    fn on_big_step_back(&mut self, _: &BigStepBack, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() {
            if self.replay_screen.is_some() {
                self.replay_nudge_ms(-1000, cx);
            } else {
                self.step_player(-1000, cx);
            }
        }
    }

    fn on_big_step_forward(
        &mut self,
        _: &BigStepForward,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            if self.replay_screen.is_some() {
                self.replay_nudge_ms(1000, cx);
            } else {
                self.step_player(1000, cx);
            }
        }
    }

    fn on_seek_start(&mut self, _: &SeekStart, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() {
            self.seek_player(0, cx);
        }
    }

    fn on_seek_end(&mut self, _: &SeekEnd, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() {
            let duration = self
                .player
                .as_ref()
                .map(|player| player.duration_ms)
                .unwrap_or(0);
            self.seek_player(duration, cx);
        }
    }

    fn on_cycle_speed(&mut self, _: &CycleSpeed, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() && self.player.is_some() {
            self.cycle_speed(cx);
        }
    }

    fn on_toggle_loop(&mut self, _: &ToggleLoop, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() && self.player.is_some() {
            self.toggle_loop(cx);
        }
    }

    fn on_previous_brake(
        &mut self,
        _: &PreviousBrake,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.player.is_some() {
            self.seek_brake(-1, cx);
        }
    }

    fn on_next_brake(&mut self, _: &NextBrake, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() && self.player.is_some() {
            self.seek_brake(1, cx);
        }
    }

    fn on_toggle_header(&mut self, _: &ToggleHeader, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() && self.player.is_some() {
            self.toggle_player_header(cx);
        }
    }

    fn on_toggle_ghost(&mut self, _: &ToggleGhost, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() && self.player.is_some() {
            self.toggle_player_ghost(cx);
        }
    }

    fn on_cycle_ruler_zoom(
        &mut self,
        _: &CycleRulerZoom,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.player.is_some() {
            self.cycle_ruler_zoom(cx);
        }
    }

    fn on_reset_map_view(
        &mut self,
        _: &ResetMapView,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.player.is_some() {
            self.reset_map_view(cx);
        }
    }

    fn on_compare_library(
        &mut self,
        _: &CompareLibrary,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none()
            && self.section == Section::Library
            && self.player.is_none()
            && self.compare.is_none()
        {
            self.toggle_compare_mode(cx);
        }
    }

    fn on_edit_lap(&mut self, _: &EditLap, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() || self.replay_screen.is_some() || self.compare.is_some() {
            return;
        }
        let lap_id = self
            .player
            .as_ref()
            .map(|player| player.lap_id.clone())
            .or_else(|| {
                (self.section == Section::Library)
                    .then(|| self.require_library_selected(cx).map(|lap| lap.lap_id))
                    .flatten()
            });
        if let Some(lap_id) = lap_id {
            self.open_edit_lap(&lap_id, window, cx);
        }
    }

    fn on_cycle_edit_tyre(
        &mut self,
        _: &CycleEditTyre,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::EditLap) {
            self.cycle_edit_tyre(cx);
        }
    }

    fn on_cycle_edit_tcs(
        &mut self,
        _: &CycleEditTcs,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::EditLap) {
            self.cycle_edit_tcs(cx);
        }
    }

    fn on_cycle_edit_brake(
        &mut self,
        _: &CycleEditBrake,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::EditLap) {
            self.cycle_edit_brake(cx);
        }
    }

    fn on_cycle_edit_event_kind(
        &mut self,
        _: &CycleEditEventKind,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::EditLap) {
            self.cycle_edit_event_kind(cx);
        }
    }

    fn on_cycle_edit_event_suggestion(
        &mut self,
        _: &CycleEditEventSuggestion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::EditLap) {
            self.cycle_edit_event_suggestion(window, cx);
        }
    }

    fn on_cycle_edit_driver_suggestion(
        &mut self,
        _: &CycleEditDriverSuggestion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::EditLap) {
            self.cycle_edit_driver_suggestion(window, cx);
        }
    }

    fn on_save_edit(&mut self, _: &SaveEdit, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay == Some(Overlay::EditLap) {
            self.commit_edit_lap(cx);
        }
    }

    fn on_export_library(
        &mut self,
        _: &ExportLibrary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() {
            self.open_export_archive(window, cx);
        }
    }

    fn on_export_csv(&mut self, _: &ExportCsv, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            return;
        }
        let lap_id = self
            .player
            .as_ref()
            .map(|player| player.lap_id.clone())
            .or_else(|| {
                (self.section == Section::Library)
                    .then(|| self.require_library_selected(cx).map(|lap| lap.lap_id))
                    .flatten()
            });
        if let Some(lap_id) = lap_id {
            self.export_lap_csv(&lap_id, window, cx);
        } else {
            self.set_notice("Select a lap first", NoticeKind::Error);
            cx.notify();
        }
    }

    fn on_select_all_laps(
        &mut self,
        _: &SelectAllLaps,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::ExportArchive) {
            self.select_all_export_laps(cx);
        }
    }

    fn on_clear_export_selection(
        &mut self,
        _: &ClearExportSelection,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay == Some(Overlay::ExportArchive) {
            self.clear_export_selection(cx);
        }
    }

    fn on_toggle_developer_tools(
        &mut self,
        _: &ToggleDeveloperTools,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.developer_tools {
            self.toggle_developer_tools(cx);
        }
    }

    fn on_record_connect(
        &mut self,
        _: &RecordConnect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.first_run_active() {
            self.open_first_run_record(window, cx);
            return;
        }
        if self.section == Section::Record && self.overlay.is_none() {
            self.toggle_connection(cx);
        }
    }

    fn on_record_capture(
        &mut self,
        _: &RecordCapture,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.section == Section::Record && self.overlay.is_none() {
            self.request_capture(cx);
        }
    }

    fn on_toggle_units(&mut self, _: &ToggleUnits, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() {
            self.toggle_units(cx);
        }
    }

    fn on_toggle_hud(&mut self, _: &ToggleHud, _window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_none() {
            self.toggle_hud(cx);
        }
    }

    fn on_toggle_event_tags(
        &mut self,
        _: &ToggleEventTags,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.toggle_event_tags(cx);
        }
    }

    fn on_refresh_events(
        &mut self,
        _: &RefreshEvents,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.refresh_events_manual(cx);
        }
    }

    fn on_save_owner_psn(&mut self, _: &SaveOwnerPsn, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_active() {
            self.save_owner_psn(window, cx);
        }
    }

    fn on_clear_owner_profile(
        &mut self,
        _: &ClearOwnerProfile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.clear_owner_profile(window, cx);
        }
    }

    fn on_refresh_owner_profile(
        &mut self,
        _: &RefreshOwnerProfile,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.refresh_owner_profile(cx);
        }
    }

    fn on_save_gridstats_key(
        &mut self,
        _: &SaveGridStatsKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.save_gridstats_key(window, cx);
        }
    }

    fn on_clear_gridstats_key(
        &mut self,
        _: &ClearGridStatsKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.clear_gridstats_key(window, cx);
        }
    }

    fn on_refresh_stale_profiles(
        &mut self,
        _: &RefreshStaleProfiles,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.refresh_stale_profiles(cx);
        }
    }

    fn on_select_next_saved_profile(
        &mut self,
        _: &SelectNextSavedProfile,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.cycle_saved_profile(1, cx);
        }
    }

    fn on_select_previous_saved_profile(
        &mut self,
        _: &SelectPreviousSavedProfile,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.cycle_saved_profile(-1, cx);
        }
    }

    fn on_refresh_selected_saved_profile(
        &mut self,
        _: &RefreshSelectedSavedProfile,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.refresh_selected_saved_profile(cx);
        }
    }

    fn on_remove_selected_saved_profile(
        &mut self,
        _: &RemoveSelectedSavedProfile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.request_remove_selected_saved_profile(window, cx);
        }
    }

    fn on_cycle_default_speed(
        &mut self,
        _: &CycleDefaultSpeed,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.cycle_default_speed(cx);
        }
    }

    fn on_cycle_chart_window(
        &mut self,
        _: &CycleChartWindow,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.cycle_chart_window(cx);
        }
    }

    fn on_toggle_open_edit_after_capture(
        &mut self,
        _: &ToggleOpenEditAfterCapture,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.toggle_open_edit_after_capture(cx);
        }
    }

    fn on_cycle_library_grouping(
        &mut self,
        _: &CycleLibraryGrouping,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.cycle_library_grouping(cx);
        }
    }

    fn on_copy_diagnostics(
        &mut self,
        _: &CopyDiagnostics,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.copy_diagnostics(cx);
        }
    }

    fn on_import_archives_from_settings(
        &mut self,
        _: &ImportArchivesFromSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.open_import_from_settings(window, cx);
        }
    }

    fn on_export_archive_from_settings(
        &mut self,
        _: &ExportArchiveFromSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.open_export_from_settings(window, cx);
        }
    }

    fn on_toggle_analytics_internal(
        &mut self,
        _: &ToggleAnalyticsInternal,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.toggle_analytics_internal(cx);
        }
    }

    fn on_check_for_updates(
        &mut self,
        _: &CheckForUpdates,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.check_for_updates_manual(cx);
    }

    fn on_open_gridstats(
        &mut self,
        _: &OpenGridStats,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.open_data_source(GRIDSTATS_URL, cx);
        }
    }

    fn on_open_gran_turismo(
        &mut self,
        _: &OpenGranTurismo,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_active() {
            self.open_data_source(GRAN_TURISMO_URL, cx);
        }
    }

    fn send_shell_command(&self, command: ShellCommand) {
        let _ = self.commands.send(command);
    }

    fn on_focus_window(&mut self, _: &FocusWindow, _window: &mut Window, _cx: &mut Context<Self>) {
        self.send_shell_command(ShellCommand::FocusWindow);
    }

    fn on_quit(&mut self, _: &Quit, _window: &mut Window, cx: &mut Context<Self>) {
        self.send_shell_command(ShellCommand::QuitRequested);
        cx.notify();
    }
}

impl AppState {
    fn render_sidebar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let build = BuildInfo::current();
        let listening = self.capture.is_running();
        let connected = listening && self.capture.snapshot().connected;
        let capture_label = if connected {
            "Telemetry connected"
        } else if listening {
            "Waiting for packets"
        } else {
            "Not connected"
        };
        let dot_color = if connected {
            theme::MINT
        } else if listening {
            theme::AMBER
        } else {
            theme::MUTED_DIM
        };
        div()
            .flex()
            .flex_col()
            .w(px(220.))
            .h_full()
            .flex_none()
            .bg(rgb(theme::PANEL))
            .border_r_1()
            .border_color(rgb(theme::BORDER_SOFT))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(4.))
                    .p(px(16.))
                    .children(Section::ALL.iter().enumerate().map(|(index, section)| {
                        let section = *section;
                        let handle = self.nav_handles[index].clone();
                        let focused = handle.is_focused(window);
                        let active = self.section == section;
                        let badge = if section == Section::Library && !self.library.is_empty() {
                            Some(self.library.len().to_string())
                        } else {
                            None
                        };
                        let bg = if active {
                            theme::tint(0x34d399, 0x26)
                        } else if focused {
                            rgb(theme::PANEL_RAISED)
                        } else {
                            rgba(0x00000000)
                        };
                        let fg = if active {
                            rgb(theme::MINT)
                        } else if focused {
                            rgb(theme::TEXT)
                        } else {
                            rgb(theme::MUTED)
                        };
                        div()
                            .id(("nav", index))
                            .track_focus(&handle)
                            .tab_index((index + 1) as isize)
                            .tab_stop(true)
                            .h(px(42.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded_md()
                            .border_1()
                            .border_color(if focused {
                                rgb(theme::MINT)
                            } else {
                                rgba(0x00000000)
                            })
                            .bg(bg)
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_section(section, window, cx)
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(div().w(px(3.)).h(px(18.)).rounded_md().bg(if active {
                                        rgb(theme::MINT)
                                    } else {
                                        rgba(0x00000000)
                                    }))
                                    .child(
                                        div()
                                            .text_color(fg)
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(section.label()),
                                    ),
                            )
                            .child(div().flex().items_center().gap(px(6.)).children(badge.map(
                                |count| {
                                    div()
                                        .px(px(7.))
                                        .py(px(1.))
                                        .rounded_md()
                                        .bg(rgb(theme::PANEL_RAISED))
                                        .text_color(rgb(theme::MUTED))
                                        .text_size(px(11.))
                                        .font_family(theme::MONO)
                                        .child(count)
                                },
                            )))
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .p(px(16.))
                    .border_t_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(
                        div()
                            .id("sidebar-commands")
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .cursor_pointer()
                            .rounded_md()
                            .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_palette(window, cx)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::MUTED))
                                    .child("Commands"),
                            )
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(px(10.))
                                    .text_color(theme::tint(theme::MUTED_DIM, 0x99))
                                    .child(mod_shortcut("K")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .w(px(10.))
                                    .h(px(10.))
                                    .rounded_full()
                                    .bg(rgb(dot_color)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::TEXT))
                                    .child(capture_label),
                            ),
                    )
                    .child(
                        div().flex().items_center().child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_md()
                                .bg(theme::tint(0x38bdf8, 0x26))
                                .text_color(rgb(theme::CYAN))
                                .text_size(px(11.))
                                .font_family(theme::MONO)
                                .child(format!(
                                    "{} {}",
                                    build.channel.as_str().to_ascii_uppercase(),
                                    build.version
                                )),
                        ),
                    ),
            )
    }

    fn render_library(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let publish_strip = self.render_publish_status_strip(cx);
        let library_groups = self.library_groups(cx);
        let rows: Vec<LapSummary> = library_groups
            .iter()
            .flat_map(|group| group.laps.iter().cloned())
            .collect();
        let count = rows.len();
        let total = self.library.len();
        let selected = self.library_selected.min(count.saturating_sub(1));
        let fastest = fastest_per_track(&self.library);
        let search_focused = self.search_field.read(cx).focus_handle().is_focused(window);
        let query = self.search_field.read(cx).content().to_owned();

        let toolbar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(30.))
                            .line_height(px(36.))
                            .text_color(rgb(theme::TEXT))
                            .child("Library"),
                    )
                    .child(
                        div()
                            .text_color(rgb(theme::MUTED))
                            .text_size(px(13.))
                            .child(if total == 0 {
                                "Your lap telemetry lives here".to_owned()
                            } else {
                                format!(
                                    "{total} {} · {} {} · Fastest per track marked",
                                    if total == 1 { "lap" } else { "laps" },
                                    fastest.len(),
                                    if fastest.len() == 1 {
                                        "track"
                                    } else {
                                        "tracks"
                                    }
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .w(px(280.))
                            .child(
                                div()
                                    .px(px(8.))
                                    .py(px(3.))
                                    .rounded_md()
                                    .bg(rgb(theme::PANEL_RAISED))
                                    .text_color(if search_focused {
                                        rgb(theme::MINT)
                                    } else {
                                        rgb(theme::MUTED_DIM)
                                    })
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .child("/"),
                            )
                            .child(div().flex_1().child(self.search_field.clone())),
                    )
                    .child(
                        action_button(
                            "sort-button",
                            format!("Sort: {}", self.sort.label()),
                            "S",
                            false,
                        )
                        .on_click(cx.listener(|this, _, _window, cx| this.cycle_sort(cx))),
                    )
                    .child(
                        action_button(
                            "compare-button-toolbar",
                            if self.compare_mode {
                                "Compare on"
                            } else {
                                "Compare"
                            },
                            "K",
                            self.compare_mode,
                        )
                        .on_click(cx.listener(|this, _, _window, cx| this.toggle_compare_mode(cx))),
                    )
                    .child(
                        action_button("import-button-toolbar", "Import backup", "I", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_overlay(Overlay::ImportArchive, window, cx)
                            })),
                    ),
            );
        let compare_banner = if self.compare_mode {
            let text = self
                .compare_primary_id
                .as_ref()
                .and_then(|id| self.library.iter().find(|summary| &summary.lap_id == id))
                .map(|primary| {
                    format!(
                        "Primary: {} · {} · {}. Pick a lap on the same track{}.",
                        primary.track_label,
                        format_lap_time(primary.lap_time_ms),
                        primary.driver_psn_id.as_deref().unwrap_or("No driver"),
                        primary
                            .event
                            .as_ref()
                            .map(|event| format!(" and event {}", event.label))
                            .unwrap_or_default()
                    )
                })
                .unwrap_or_else(|| "Compare: pick a primary lap".to_owned());
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .px(px(12.))
                .py(px(8.))
                .rounded_md()
                .bg(theme::tint(0x38bdf8, 0x26))
                .text_size(px(12.))
                .text_color(rgb(theme::CYAN))
                .child(text)
        } else {
            div()
        };

        let body = if total == 0 && self.first_run_active() {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    panel()
                        .w(px(620.))
                        .p(px(32.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(20.))
                                .child("Welcome to LapCraft"),
                        )
                        .child(
                            div()
                                .text_color(rgb(theme::MUTED))
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .text_align(gpui::TextAlign::Center)
                                .child("Laps, telemetry and replay clips stay local on this device. No account is required. Usage analytics and crash reports stay off until you opt in from Settings."),
                        )
                        .child(
                            div()
                                .text_color(rgb(theme::MUTED))
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .text_align(gpui::TextAlign::Center)
                                .child("The PS5 address is only needed when you connect from Record. Set it in Settings."),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(10.))
                                .pt(px(8.))
                                .child(
                                    action_button("first-run-open-record", "Open Record", "C", true)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_first_run_record(window, cx)
                                        })),
                                )
                                .child(
                                    action_button("first-run-import-backup", "Import backup", "I", false)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_first_run_import(window, cx)
                                        })),
                                ),
                        ),
                )
        } else if total == 0 {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    panel()
                        .w(px(560.))
                        .p(px(32.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.))
                        .child(div().font_weight(FontWeight::BOLD).text_size(px(20.)).child("No laps yet"))
                        .child(
                            div()
                                .text_color(rgb(theme::MUTED))
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .text_align(gpui::TextAlign::Center)
                                .child("Connect to your PS5 in Record to capture a lap. You can also import a library backup exported from LapCraft on Android."),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(10.))
                                .pt(px(8.))
                                .child(
                                    action_button("open-record", "Open Record", "C", true)
                                        .on_click(cx.listener(|this, _, window, cx| this.set_section(Section::Record, window, cx))),
                                )
                                .child(
                                    action_button("import-button-empty", "Import backup", "I", false)
                                        .on_click(cx.listener(|this, _, window, cx| this.open_overlay(Overlay::ImportArchive, window, cx))),
                                ),
                        ),
                )
        } else if count == 0 {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    panel()
                        .w(px(460.))
                        .p(px(28.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(10.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(18.)).child("No laps match"))
                        .child(
                            div()
                                .text_color(rgb(theme::MUTED))
                                .text_size(px(13.))
                                .child(format!("Nothing matches “{query}”. Clear the search to see all {total} laps.")),
                        ),
                )
        } else {
            let event_grouping = self.settings.library_grouping == LibraryGrouping::Event;
            let past_lap_count: usize = library_groups
                .iter()
                .filter(|group| group.status == Some(EventStatus::Lapsed))
                .map(|group| group.laps.len())
                .sum();
            let past_event_count = library_groups
                .iter()
                .filter(|group| group.status == Some(EventStatus::Lapsed))
                .count();
            let mut show_past_header = event_grouping && past_lap_count > 0;
            let mut row_index = 0usize;
            let mut children: Vec<gpui::AnyElement> = Vec::new();
            for group in library_groups {
                if show_past_header && group.status == Some(EventStatus::Lapsed) {
                    show_past_header = false;
                    let summary = if past_event_count == 0 {
                        format!(
                            "Past events · {} {}",
                            past_lap_count,
                            if past_lap_count == 1 { "lap" } else { "laps" }
                        )
                    } else {
                        format!(
                            "Past events · {} {} · {} {}",
                            past_lap_count,
                            if past_lap_count == 1 { "lap" } else { "laps" },
                            past_event_count,
                            if past_event_count == 1 {
                                "event"
                            } else {
                                "events"
                            }
                        )
                    };
                    children.push(
                        div()
                            .pt(px(18.))
                            .pb(px(4.))
                            .px(px(4.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13.))
                            .text_color(rgb(theme::MUTED))
                            .child(summary)
                            .into_any_element(),
                    );
                }
                let group_len = group.laps.len();
                let group_rows: Vec<(usize, LapSummary)> = group
                    .laps
                    .into_iter()
                    .enumerate()
                    .map(|(offset, lap)| (row_index + offset, lap))
                    .collect();
                row_index += group_len;
                let fastest_in_group = group_rows
                    .iter()
                    .filter_map(|(_, summary)| {
                        fastest
                            .contains(&summary.lap_id)
                            .then_some(summary.lap_time_ms)
                    })
                    .min();
                let group_fastest_id = group_rows
                    .iter()
                    .find(|(_, summary)| fastest.contains(&summary.lap_id))
                    .map(|(_, summary)| summary.lap_id.clone());
                let header_label = if event_grouping {
                    group.label
                } else {
                    group.label.to_uppercase()
                };
                let mut header_left = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(rgb(theme::MINT)),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child(header_label),
                    );
                if event_grouping
                    && let Some(event) = group.event.as_ref()
                    && let Some((start_ms, end_ms)) = event.start_ms.zip(event.end_ms)
                {
                    header_left = header_left.child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED_DIM))
                            .child(event_range_label(start_ms, end_ms, local_offset_seconds())),
                    );
                }
                let group_best = if event_grouping {
                    Some(group.best_lap_ms)
                } else {
                    fastest_in_group
                };
                if let Some(time) = group_best.filter(|time| *time > 0) {
                    header_left = header_left.child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::MUTED_DIM))
                            .child(format!("best {}", format_lap_time(time))),
                    );
                }
                children.push(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(px(16.))
                        .pb(px(6.))
                        .px(px(4.))
                        .child(header_left)
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED_DIM))
                                .child(format!(
                                    "{} {}",
                                    group_rows.len(),
                                    if group_rows.len() == 1 { "lap" } else { "laps" }
                                )),
                        )
                        .into_any_element(),
                );
                for (index, summary) in group_rows {
                    let is_selected = index == selected;
                    let is_fastest = fastest.contains(&summary.lap_id);
                    let strongest = group_fastest_id.as_ref() == Some(&summary.lap_id);
                    let _ = strongest;
                    let lap_id = summary.lap_id.clone();
                    let time_color = if is_fastest {
                        rgb(theme::MINT)
                    } else {
                        rgb(theme::TEXT)
                    };
                    let mut badges = div().flex().items_center().gap(px(6.));
                    if self.compare_mode
                        && self.compare_primary_id.as_deref() == Some(summary.lap_id.as_str())
                    {
                        badges =
                            badges.child(pill("Primary", theme::MINT, theme::tint(0x34d399, 0x26)));
                    }
                    if is_fastest {
                        badges = badges.child(pill(
                            "Fastest",
                            theme::AMBER,
                            theme::tint(0xfbbf24, 0x33),
                        ));
                    }
                    if summary.origin == LapOrigin::Fetched {
                        badges = badges
                            .child(pill("Fetched", theme::MUTED, rgb(theme::PANEL_RAISED)))
                            .child(pill(
                                "Read-only",
                                theme::MUTED_DIM,
                                rgb(theme::PANEL_RAISED),
                            ));
                    }
                    if let Some(label) = published_pill_label(summary.published_state.status()) {
                        badges =
                            badges.child(pill(label, theme::CYAN, theme::tint(0x38bdf8, 0x26)));
                    }
                    if summary.has_replay {
                        badges =
                            badges.child(pill("Replay", theme::CYAN, theme::tint(0x38bdf8, 0x26)));
                    }
                    if summary.replay_pending {
                        badges = badges.child(pill(
                            "Pending",
                            theme::AMBER,
                            theme::tint(0xfbbf24, 0x26),
                        ));
                    }
                    if let Some(tyre) = summary.tyre {
                        let color = theme::TYRE_COLORS[tyre as usize % theme::TYRE_COLORS.len()];
                        badges =
                            badges.child(pill(tyre.code(), color, theme::tint(0x1a2226, 0x1a)));
                    }
                    if let Some(event) = summary.event.as_ref() {
                        badges = badges.child(pill(
                            &event.label,
                            theme::MUTED,
                            rgb(theme::PANEL_RAISED),
                        ));
                    }
                    let sub_line = format!(
                        "{} · {}{}",
                        self.car_label(summary.car_code, &summary.car_name),
                        summary
                            .driver_psn_id
                            .as_deref()
                            .map(|id| format!("{id} · "))
                            .unwrap_or_default(),
                        format_date(&summary.created_at),
                    );
                    let bytes =
                        summary.telemetry_bytes + summary.video_bytes + summary.pending_bytes;
                    let row = div()
                        .id(("lap-row", index))
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .h(px(60.))
                        .px(px(14.))
                        .rounded_md()
                        .border_1()
                        .border_color(if is_selected {
                            theme::tint(0x34d399, 0x59)
                        } else {
                            rgba(0x00000000)
                        })
                        .bg(if is_selected {
                            theme::tint(0x34d399, 0x14)
                        } else {
                            rgb(theme::PANEL)
                        })
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
                        .on_click(cx.listener(move |this, _, _window, cx| {
                            this.library_selected = index;
                            this.activate_library_row(&lap_id, cx);
                        }))
                        .child(
                            div()
                                .w(px(132.))
                                .font_family(theme::MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(20.))
                                .text_color(time_color)
                                .child(format_lap_time(summary.lap_time_ms)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .flex_1()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_size(px(14.))
                                        .text_color(rgb(theme::TEXT))
                                        .child(if summary.track_label.trim().is_empty() {
                                            "Unknown track".to_owned()
                                        } else {
                                            summary.track_label.clone()
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::MUTED))
                                        .child(sub_line),
                                ),
                        )
                        .child(badges)
                        .child(
                            div()
                                .w(px(66.))
                                .text_align(gpui::TextAlign::Right)
                                .font_family(theme::MONO)
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED_DIM))
                                .child(format_bytes(bytes)),
                        );
                    children.push(row.into_any_element());
                }
            }
            div().flex().flex_col().flex_1().gap_1().children(children)
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .p(px(24.))
            .gap(px(14.))
            .child(toolbar)
            .children(publish_strip)
            .child(compare_banner)
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                action_button("edit-selected-library", "Edit", "E", false)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(lap) = this.require_library_selected(cx) {
                                            this.open_edit_lap(&lap.lap_id, window, cx);
                                        }
                                    })),
                            )
                            .child(
                                action_button("export-library", "Export", mod_shortcut("E"), false)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_export_archive(window, cx)
                                    })),
                            ),
                    ),
            )
    }

    fn render_record(&self, cx: &mut Context<Self>) -> Div {
        let has_address = !self.settings.ps5_ip.is_empty();
        let listening = self.capture.is_running();
        let state_snapshot = self.capture.snapshot();
        let connected = state_snapshot.connected;
        let capturing = state_snapshot.capture_state == lapcraft_domain::CaptureState::Capturing;
        let state_title = if connected {
            format!("Connected · {:.0} pps", state_snapshot.packets_per_second)
        } else if listening {
            "Listening for packets".to_owned()
        } else {
            "Not connected".to_owned()
        };
        let dot_color = if connected {
            theme::MINT
        } else if listening {
            theme::AMBER
        } else {
            theme::MUTED_DIM
        };
        let sample = Sample {
            speed_mps: state_snapshot.speed_mps,
            gear: state_snapshot.gear,
            throttle: state_snapshot.throttle,
            brake: state_snapshot.brake,
            rpm: state_snapshot.rpm,
            ..Sample::test_sample(0, 0, 0)
        };
        let speed_label = format!(
            "{:.0}",
            speed_value(sample.speed_mps, self.settings.imperial_units)
        );
        let unit = speed_unit(self.settings.imperial_units);
        let capture_line = match &state_snapshot.capture_state {
            lapcraft_domain::CaptureState::Idle => None,
            lapcraft_domain::CaptureState::Capturing => Some((
                "Capture armed. Cross the line to finish the lap.".to_owned(),
                theme::MINT,
            )),
            lapcraft_domain::CaptureState::Saved { lap_time_ms, .. } => Some((
                format!("Saved lap · {}", format_lap_time(*lap_time_ms)),
                theme::MINT,
            )),
            lapcraft_domain::CaptureState::Rejected(reason) => Some((reason.clone(), theme::RED)),
        };
        let can_capture = connected && state_snapshot.lap_start_observed;
        let recent = self.library.iter().take(4).cloned().collect::<Vec<_>>();

        let address_callout = if has_address {
            None
        } else {
            Some(
                panel()
                    .p(px(16.))
                    .border_color(rgb(theme::AMBER))
                    .bg(theme::tint(0xfbbf24, 0x22))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::AMBER)).child("Set your PS5 address"))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::MUTED))
                                    .child("Record needs the PS5 IPv4 address before it can listen for GT7 telemetry."),
                            ),
                    )
                    .child(
                        action_button("open-settings", "Open Settings", mod_shortcut("4"), true)
                            .on_click(cx.listener(|this, _, window, cx| this.set_section(Section::Settings, window, cx))),
                    ),
            )
        };

        let live_values = div()
            .flex()
            .items_center()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(44.))
                            .line_height(px(48.))
                            .text_color(rgb(if connected {
                                theme::TEXT
                            } else {
                                theme::MUTED_DIM
                            }))
                            .child(speed_label),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child(unit),
                    ),
            )
            .child(
                div()
                    .w(px(64.))
                    .h(px(64.))
                    .rounded_lg()
                    .bg(rgb(theme::PANEL_RAISED))
                    .border_1()
                    .border_color(rgb(theme::HAIRLINE))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(26.))
                            .text_color(rgb(theme::AMBER))
                            .child(if sample.gear <= 0 {
                                "N".to_owned()
                            } else {
                                sample.gear.to_string()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED_DIM))
                            .child("GEAR"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(bar_row(
                        "Throttle",
                        sample.throttle as f32 / 255.0,
                        theme::MINT,
                        format!("{}%", sample.throttle * 100 / 255),
                    ))
                    .child(bar_row(
                        "Brake",
                        sample.brake as f32 / 255.0,
                        theme::RED,
                        format!("{}%", sample.brake * 100 / 255),
                    ))
                    .child(bar_row(
                        "RPM",
                        (sample.rpm / 9000.0).clamp(0.0, 1.0),
                        theme::AMBER,
                        format!("{:.0}", sample.rpm),
                    )),
            );
        let stat_tile = |label: &'static str, value: String| {
            panel()
                .flex_1()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::MUTED_DIM))
                        .child(label),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(18.))
                        .text_color(rgb(theme::TEXT))
                        .child(value),
                )
        };
        let mut stats = div()
            .flex()
            .gap(px(10.))
            .child(stat_tile(
                "PACKETS / S",
                format!("{:.0}", state_snapshot.packets_per_second),
            ))
            .child(stat_tile(
                "ACCEPTED",
                state_snapshot.accepted_packets.to_string(),
            ))
            .child(stat_tile("RAW", state_snapshot.raw_packets.to_string()))
            .child(stat_tile(
                "FOREIGN",
                state_snapshot.foreign_packets.to_string(),
            ))
            .child(stat_tile(
                "DECODE ERRORS",
                state_snapshot.decode_errors.to_string(),
            ));
        if !state_snapshot.last_decode_failure.is_empty() {
            stats = stats.child(
                div()
                    .flex()
                    .items_center()
                    .px(px(10.))
                    .rounded_md()
                    .bg(theme::tint(0xf43f5e, 0x26))
                    .text_size(px(11.))
                    .font_family(theme::MONO)
                    .text_color(rgb(theme::RED))
                    .child(format!(
                        "last failure: {}",
                        state_snapshot.last_decode_failure
                    )),
            );
        }

        let recent_laps = if recent.is_empty() {
            div()
                .text_color(rgb(theme::MUTED))
                .text_size(px(13.))
                .child("Captured laps appear here and in Library.")
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(recent.into_iter().map(|summary| {
                    let lap_id = summary.lap_id.clone();
                    div()
                        .id(format!("recent-{}", summary.lap_id))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.))
                        .h(px(40.))
                        .rounded_md()
                        .bg(rgb(theme::PANEL_RAISED))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::HAIRLINE)))
                        .on_click(
                            cx.listener(move |this, _, _window, cx| this.open_lap(&lap_id, cx)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .child(
                                    div()
                                        .font_family(theme::MONO)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme::MINT))
                                        .child(format_lap_time(summary.lap_time_ms)),
                                )
                                .child(div().font_weight(FontWeight::MEDIUM).child(
                                    if summary.track_label.trim().is_empty() {
                                        "Unknown track".to_owned()
                                    } else {
                                        summary.track_label.clone()
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(theme::MUTED))
                                        .child(summary.car_name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_family(theme::MONO)
                                .text_color(rgb(theme::MUTED_DIM))
                                .child(format_date(&summary.created_at)),
                        )
                }))
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .p(px(24.))
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().font_weight(FontWeight::BLACK).text_size(px(30.)).line_height(px(36.)).child("Record"))
                    .child(
                        div()
                            .text_color(rgb(theme::MUTED))
                            .text_size(px(13.))
                            .child(if has_address { format!("GT7 telemetry over UDP · listening on port 33740 · PS5 {}", self.settings.ps5_ip) } else { "GT7 telemetry over UDP · PS5 address not set".to_owned() }),
                    ),
            )
            .children(address_callout)
            .child(
                panel()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(rgb(dot_color)))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(16.)).text_color(rgb(theme::TEXT)).child(state_title))
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(rgb(theme::MUTED))
                                                    .child(if connected {
                                                        format!("Last packet {} ms ago · lap {} · {} flag", state_snapshot.last_packet_age_ms, state_snapshot.lap_count, if state_snapshot.flags & 1 != 0 { "on track" } else { "off track" })
                                                    } else if listening {
                                                        "Waiting for GT7 telemetry. The PS5 must be on the same network and a session must be active.".to_owned()
                                                    } else {
                                                        if has_address { "Choose Connect to start listening.".to_owned() } else { "Set the PS5 address in Settings, then connect.".to_owned() }
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        action_button("connect-button", if listening { "Disconnect" } else { "Connect" }, "C", false)
                                            .on_click(cx.listener(|this, _, _window, cx| this.toggle_connection(cx))),
                                    )
                                    .child(
                                        action_button(
                                            "capture-button",
                                            if capturing { "Cancel capture" } else { "Capture this lap" },
                                            "L",
                                            can_capture || capturing,
                                        )
                                        .on_click(cx.listener(|this, _, _window, cx| this.request_capture(cx))),
                                    ),
                            ),
                    )
                    .children(capture_line.map(|(text, color)| {
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded_md()
                            .bg(if color == theme::RED { theme::tint(0xf43f5e, 0x26) } else { theme::tint(0x34d399, 0x26) })
                            .text_size(px(13.))
                            .text_color(rgb(color))
                            .child(text)
                    }))
                    .child(stats),
            )
            .child(
                panel()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(15.)).child("Live telemetry"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(14.))
                                    .child(meta_item("LAP COUNT", state_snapshot.lap_count.to_string()))
                                    .child(meta_item("LAST LAP", if state_snapshot.last_lap_time_ms > 0 { format_lap_time(state_snapshot.last_lap_time_ms) } else { "-".to_owned() }))
                                    .child(meta_item("CAR CODE", state_snapshot.car_code.to_string())),
                            ),
                    )
                    .child(live_values),
            )
            .child(
                panel()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(15.)).child("Recent laps"))
                    .child(recent_laps),
            )
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let units = self.settings.imperial_units;
        let hud = self.settings.telemetry_hud;
        let speed = self.settings.default_playback_speed;
        let chart_window = self.settings.chart_window_seconds;
        let open_edit = self.settings.open_edit_after_capture;
        let hide_from_dock = self.settings.hide_from_dock;
        let grouping = self.settings.library_grouping;
        let event_tags = self.settings.event_tags;
        let refreshing_events = self.event_refresh_task.is_some();
        let last_updated = format_event_timestamp(self.event_cache.last_fetched_at_ms());
        let owner = self.profile_book.owner();
        let now_ms = current_time_ms();
        let expect_rating = self.has_gridstats_key();
        let profiles = self.profile_book.profiles_sorted();
        let selected_profile = if profiles.is_empty() {
            0
        } else {
            self.profile_selected.min(profiles.len() - 1)
        };
        let owner_psn_key = self.profile_book.owner_psn.clone();
        let stale_count = self.stale_profile_count();
        let event_status = self.event_status.clone();
        let profile_status = self.profile_status.clone();
        let key_status = self.key_status.clone();
        let has_key = self.has_gridstats_key();
        let profiles_refreshing = self.profile_task.is_some();
        let developer = self.settings.developer_tools;
        let analytics_internal = self.settings.analytics_internal.unwrap_or(false);
        let receive_from_iphone = self.settings.receive_from_iphone;
        let receive_snapshot = self.receive_runtime.snapshot();
        let phone_status = if receive_snapshot.running {
            "Ready on this network.".to_owned()
        } else if let Some(error) = receive_snapshot.error.clone() {
            error
        } else {
            "Phone transfer is off.".to_owned()
        };
        let update_description = self.update_about_description();
        let (update_pill_label, update_pill_color) = self.update_about_pill();
        let update_status = self.update_coordinator.status().clone();
        let update_unavailable = self.update_unavailable_reason().is_some();
        let update_show_prompt = matches!(update_status, UpdateStatus::Available);
        let update_can_check = !update_unavailable
            && !update_status.is_busy()
            && !matches!(
                update_status,
                UpdateStatus::Available | UpdateStatus::Installed { .. }
            );

        let mut owner_row = settings_row("Owner profile", "Profile from GT GridStats.");
        if let Some(profile) = owner.as_ref() {
            let flag = profile
                .country_code
                .clone()
                .unwrap_or_else(|| "--".to_owned());
            let rating = profile_rating_label(profile, now_ms);
            let mut details = div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(2.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(13.))
                        .text_color(rgb(theme::TEXT))
                        .child(profile.nickname.clone()),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED))
                        .child(format!("{} · {flag}", profile.psn_id)),
                );
            if let Some(rating) = rating {
                details = details.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED_DIM))
                        .child(rating),
                );
            }
            owner_row = owner_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(details)
                    .child(
                        action_button(
                            "settings-refresh-owner",
                            "Refresh",
                            shift_shortcut("F"),
                            false,
                        )
                        .on_click(
                            cx.listener(|this, _, _window, cx| this.refresh_owner_profile(cx)),
                        ),
                    ),
            );
        } else {
            owner_row = owner_row.child(pill("Not set", theme::MUTED, rgb(theme::PANEL_RAISED)));
        }

        let mut profiles_panel = settings_panel("DRIVER PROFILES")
            .child(
                settings_row(
                    "Owner PSN",
                    "Default driver for new laps. Changing it does not change existing laps.",
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().w(px(190.)).child(self.owner_field.clone()))
                        .child(
                            action_button("save-owner-psn", "Save", shift_shortcut("P"), true)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_owner_psn(window, cx)
                                })),
                        )
                        .child(
                            action_button(
                                "clear-owner-profile",
                                "Remove",
                                shift_shortcut("O"),
                                false,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| this.clear_owner_profile(window, cx),
                            )),
                        ),
                ),
            )
            .child(owner_row);
        if let Some(status) = profile_status {
            profiles_panel = profiles_panel.child(
                div()
                    .py(px(4.))
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED))
                    .child(status),
            );
        }
        profiles_panel = profiles_panel
            .child(
                settings_row(
                    "GridStats API key",
                    "Optional. Enables DR/SR ratings and event feeds. Stored in the system credential store.",
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .w(px(190.))
                                .child(self.gridstats_field.clone()),
                        )
                        .child(
                            action_button("save-gridstats-key", "Save", shift_shortcut("K"), true).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.save_gridstats_key(window, cx)
                                }),
                            ),
                        )
                        .child(
                            action_button("clear-gridstats-key", "Clear", shift_shortcut("C"), false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.clear_gridstats_key(window, cx)
                                }),
                            ),
                        ),
                ),
            );
        if let Some(status) = key_status {
            profiles_panel = profiles_panel.child(
                div()
                    .pb(px(4.))
                    .text_size(px(11.))
                    .text_color(rgb(if self.key_storage_available {
                        theme::MUTED_DIM
                    } else {
                        theme::AMBER
                    }))
                    .child(status),
            );
        } else if has_key {
            profiles_panel = profiles_panel.child(
                div()
                    .pb(px(4.))
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("A GridStats API key is stored."),
            );
        }
        profiles_panel = profiles_panel.child(
            div()
                .pt(px(10.))
                .pb(px(4.))
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED_DIM))
                .child("SAVED PROFILES"),
        );
        if profiles.is_empty() {
            profiles_panel = profiles_panel.child(
                div()
                    .pb(px(8.))
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED))
                    .child("Drivers from your laps appear here."),
            );
        }
        for (index, profile) in profiles.iter().enumerate() {
            let stale = needs_refresh(profile, now_ms, expect_rating, RATING_MAX_AGE_MS);
            let psn = profile.psn_id.clone();
            let remove_psn = psn.clone();
            let flag = profile
                .country_code
                .clone()
                .unwrap_or_else(|| "--".to_owned());
            let is_owner = owner_psn_key
                .as_deref()
                .is_some_and(|owner| owner.eq_ignore_ascii_case(&psn));
            let rating = profile_rating_label(profile, now_ms);
            let mut detail = format!("{} · {flag}", profile.psn_id);
            if let Some(rating) = rating {
                detail.push_str(format!(" · {rating}").as_str());
            }
            let mut buttons = div().flex().items_center().gap(px(6.));
            if stale {
                buttons = buttons.child(
                    action_button(("settings-profile-refresh", index), "Refresh", "", false)
                        .on_click(cx.listener(move |this, _, _window, cx| {
                            this.refresh_single_profile(&psn, cx)
                        })),
                );
            }
            buttons = buttons.child(
                action_button(("settings-profile-remove", index), "Remove", "", false).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.request_remove_profile(&remove_psn, window, cx)
                    }),
                ),
            );
            profiles_panel = profiles_panel.child(
                div()
                    .id(("settings-profile-row", index))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .py(px(8.))
                    .px(px(6.))
                    .rounded_md()
                    .bg(if index == selected_profile {
                        rgb(theme::PANEL_RAISED)
                    } else {
                        rgba(0x00000000)
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .flex_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.))
                                            .child(profile.nickname.clone()),
                                    )
                                    .children(is_owner.then(|| {
                                        pill("Owner", theme::MINT, theme::tint(0x34d399, 0x26))
                                    })),
                            )
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED))
                                    .child(detail),
                            ),
                    )
                    .child(buttons),
            );
        }
        if stale_count > 0 {
            profiles_panel = profiles_panel.child(
                settings_row(
                    format!("Refresh profiles ({stale_count})"),
                    "Refresh fetches missing profiles and ratings older than an hour from GT GridStats.",
                )
                .child(
                    action_button(
                        "settings-refresh-stale-profiles",
                        if profiles_refreshing {
                            "Refreshing…"
                        } else {
                            "Refresh profiles"
                        },
                        shift_shortcut("U"),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _window, cx| this.refresh_stale_profiles(cx))),
                ),
            );
        }

        let event_panel = settings_panel("EVENT TAGS")
            .child(
                settings_row(
                    "Event tags",
                    "Tag laps with Daily Races, Time Trials, and World Series rounds. Uses your GT GridStats key and the official GT championship schedule.",
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            segment_button("settings-event-tags-on", "On", event_tags).on_click(
                                cx.listener(|this, _, _window, cx| {
                                    if !this.settings.event_tags {
                                        this.toggle_event_tags(cx);
                                    }
                                }),
                            ),
                        )
                        .child(
                            segment_button("settings-event-tags-off", "Off", !event_tags).on_click(
                                cx.listener(|this, _, _window, cx| {
                                    if this.settings.event_tags {
                                        this.toggle_event_tags(cx);
                                    }
                                }),
                            ),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(6.))
                    .child(
                        action_button(
                            "settings-refresh-events",
                            if refreshing_events {
                                "Refreshing…"
                            } else {
                                "Refresh events"
                            },
                            shift_shortcut("R"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.refresh_events_manual(cx)
                        })),
                    )
                    .children(event_status.map(|status| {
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED))
                            .child(status)
                    })),
            )
            .child(
                div()
                    .pb(px(8.))
                    .font_family(theme::MONO)
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child(format!("Last updated: {last_updated}")),
            );

        div()
            .id("settings-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_w(px(0.))
            .h_full()
            .min_h(px(0.))
            .overflow_y_scroll()
            .p(px(24.))
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(30.))
                            .line_height(px(36.))
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .text_color(rgb(theme::MUTED))
                            .text_size(px(13.))
                            .child("Account, display, capture, and data"),
                    ),
            )
            .child(self.render_settings_account(cx))
            .child(
                settings_panel("DISPLAY AND PLAYBACK")
                    .child(
                        settings_row("Units", "Used by the live telemetry view, player and stats.")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        segment_button("segment-metric", "Metric", !units)
                                            .on_click(cx.listener(
                                                |this, _, _window, cx| {
                                                    if this.settings.imperial_units {
                                                        this.toggle_units(cx);
                                                    }
                                                },
                                            )),
                                    )
                                    .child(
                                        segment_button("segment-imperial", "Imperial", units)
                                            .on_click(cx.listener(
                                                |this, _, _window, cx| {
                                                    if !this.settings.imperial_units {
                                                        this.toggle_units(cx);
                                                    }
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        settings_row("Telemetry HUD", "Show the current pedal trace over the player.")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        segment_button("segment-on", "On", hud)
                                            .on_click(cx.listener(
                                                |this, _, _window, cx| {
                                                    if !this.settings.telemetry_hud {
                                                        this.toggle_hud(cx);
                                                    }
                                                },
                                            )),
                                    )
                                    .child(
                                        segment_button("segment-off", "Off", !hud)
                                            .on_click(cx.listener(
                                                |this, _, _window, cx| {
                                                    if this.settings.telemetry_hud {
                                                        this.toggle_hud(cx);
                                                    }
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        settings_row(
                            "Default playback speed",
                            "Starting speed for the lap player and compare screen.",
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .children(DEFAULT_PLAYBACK_SPEEDS.into_iter().map(|option| {
                                    let id = match option {
                                        value if (value - 0.5).abs() < 0.01 => "settings-speed-0.5",
                                        value if (value - 1.0).abs() < 0.01 => "settings-speed-1",
                                        value if (value - 1.5).abs() < 0.01 => "settings-speed-1.5",
                                        _ => "settings-speed-2",
                                    };
                                    let active = (speed - option).abs() < 0.01;
                                    segment_button(id, speed_label(option), active).on_click(
                                        cx.listener(move |this, _, _window, cx| {
                                            this.set_default_speed(option, cx)
                                        }),
                                    )
                                })),
                        ),
                    )
                    .child(
                        settings_row(
                            "Chart window",
                            "Telemetry chart time shown on each side of the cursor.",
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .children(CHART_WINDOW_OPTIONS.into_iter().map(|option| {
                                    let id = match option {
                                        2 => "settings-chart-2",
                                        3 => "settings-chart-3",
                                        5 => "settings-chart-5",
                                        _ => "settings-chart-10",
                                    };
                                    segment_button(id, format!("±{option}s"), chart_window == option)
                                        .on_click(cx.listener(move |this, _, _window, cx| {
                                            this.set_chart_window(option, cx)
                                        }))
                                })),
                        ),
                    ),
            )
            .child(
                settings_panel("CAPTURE")
                    .child(
                        settings_row(
                            "PS5 address",
                            "GT7 telemetry destination. Find it in PS5 Settings > Network > View Connection Status.",
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(div().w(px(190.)).child(self.ps5_field.clone()))
                                .child(
                                    action_button("save-ps5", "Save", "↵", true).on_click(
                                        cx.listener(|this, _, window, cx| {
                                            this.save_ps5(window, cx)
                                        }),
                                    ),
                                )
                                .child(
                                    action_button("clear-ps5", "Clear", "", false).on_click(
                                        cx.listener(|this, _, window, cx| {
                                            this.clear_ps5(window, cx)
                                        }),
                                    ),
                                ),
                        ),
                    )
                    .child(
                        settings_row(
                            "Open lap details after capture",
                            "Opens lap details when a lap is saved so you can set the driver and event tag.",
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    segment_button(
                                        "settings-open-edit-on",
                                        "On",
                                        open_edit,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if !this.settings.open_edit_after_capture {
                                            this.toggle_open_edit_after_capture(cx);
                                        }
                                    })),
                                )
                                .child(
                                    segment_button(
                                        "settings-open-edit-off",
                                        "Off",
                                        !open_edit,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if this.settings.open_edit_after_capture {
                                            this.toggle_open_edit_after_capture(cx);
                                        }
                                    })),
                                ),
                        ),
                    ),
            )
            .child(
                settings_panel("PHONE TRANSFER")
                    .child(
                        settings_row(
                            "Receive from iPhone",
                            "Accepts clips from a Shortcut on the same Wi-Fi. Off by default.",
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    segment_button(
                                        "settings-phone-receive-on",
                                        "On",
                                        receive_from_iphone,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if !this.settings.receive_from_iphone {
                                            this.toggle_receive_from_iphone(cx);
                                        }
                                    })),
                                )
                                .child(
                                    segment_button(
                                        "settings-phone-receive-off",
                                        "Off",
                                        !receive_from_iphone,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if this.settings.receive_from_iphone {
                                            this.toggle_receive_from_iphone(cx);
                                        }
                                    })),
                                ),
                        ),
                    )
                    .children(receive_from_iphone.then(|| {
                        settings_row("iPhone Shortcut", phone_status).child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    action_button("settings-phone-setup", "Set up", "", false)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_phone_transfer(window, cx)
                                        })),
                                )
                                .child(
                                    action_button("settings-phone-copy", "Copy link", "", false)
                                        .on_click(cx.listener(|this, _, _window, cx| {
                                            this.copy_phone_link(cx)
                                        })),
                                ),
                        )
                    })),
            )
            .children(self.has_desktop_settings().then(|| {
                settings_panel("DESKTOP").child(
                    settings_row("Hide from Dock", "Hide the LapCraft icon from the Dock while it runs.")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    segment_button(
                                        "settings-hide-from-dock-on",
                                        "On",
                                        hide_from_dock,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if !this.settings.hide_from_dock {
                                            this.toggle_hide_from_dock(cx);
                                        }
                                    })),
                                )
                                .child(
                                    segment_button(
                                        "settings-hide-from-dock-off",
                                        "Off",
                                        !hide_from_dock,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if this.settings.hide_from_dock {
                                            this.toggle_hide_from_dock(cx);
                                        }
                                    })),
                                ),
                        ),
                )
            }))
            .child(self.render_replay_defaults(cx))
            .child(
                settings_panel("LIBRARY").child(
                    settings_row("Group by", "Group library laps by event or track.")
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    segment_button(
                                        "settings-group-event",
                                        "Event",
                                        grouping == LibraryGrouping::Event,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if this.settings.library_grouping != LibraryGrouping::Event {
                                            this.set_library_grouping(LibraryGrouping::Event, cx);
                                        }
                                    })),
                                )
                                .child(
                                    segment_button(
                                        "settings-group-track",
                                        "Track",
                                        grouping == LibraryGrouping::Track,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if this.settings.library_grouping != LibraryGrouping::Track {
                                            this.set_library_grouping(LibraryGrouping::Track, cx);
                                        }
                                    })),
                                ),
                        ),
                ),
            )
            .child(event_panel)
            .child(profiles_panel)
            .child(
                settings_panel("PRIVACY")
                    .child(
                        settings_row(
                            "Usage analytics and crash reports",
                            "Opt-in and off by default. Shares anonymous event counts and crash reports with PostHog to help find bugs and see which parts get used. Never sends account email, PSN ID, lap times, car or event names, file names or telemetry contents.",
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    segment_button(
                                        "settings-analytics-on",
                                        "On",
                                        self.settings.analytics_enabled,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if !this.settings.analytics_enabled {
                                            this.toggle_analytics_consent(cx);
                                        }
                                    })),
                                )
                                .child(
                                    segment_button(
                                        "settings-analytics-off",
                                        "Off",
                                        !self.settings.analytics_enabled,
                                    )
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        if this.settings.analytics_enabled {
                                            this.toggle_analytics_consent(cx);
                                        }
                                    })),
                                ),
                        ),
                    )
                    .child(
                        settings_row(
                            "Copy diagnostics",
                            "Copy app, lap and cache facts to the clipboard.",
                        )
                        .id("settings-privacy-copy-diagnostics")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _window, cx| this.copy_diagnostics(cx)))
                        .child(pill("Copy", theme::MINT, theme::tint(0x34d399, 0x26))),
                    ),
            )
            .children(developer.then(|| {
                settings_panel("DEVELOPER")
                    .child(
                        settings_row(
                            "Developer tools",
                            "Shows clip re-encode and diagnostic actions on this device.",
                        )
                        .child(
                            action_button(
                                "toggle-developer-tools",
                                if developer { "On" } else { "Off" },
                                "",
                                developer,
                            )
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.toggle_developer_tools(cx)
                            })),
                        ),
                    )
                    .child(
                        settings_row(
                            "Analytics internal",
                            "Excludes this install from product reporting. It does not send data by itself.",
                        )
                        .child(
                            action_button(
                                "toggle-analytics-internal",
                                if analytics_internal { "On" } else { "Off" },
                                shift_shortcut("J"),
                                analytics_internal,
                            )
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.toggle_analytics_internal(cx)
                            })),
                        ),
                    )
            }))
            .child(
                settings_panel("ABOUT")
                    .child(
                        settings_row(
                            "Welcome tour",
                            "Walk through each screen and the command palette.",
                        )
                        .child(
                            action_button("settings-welcome-tour", "Show tour", "", false).on_click(
                                cx.listener(|this, _, window, cx| this.start_onboarding(window, cx)),
                            ),
                        ),
                    )
                    .child({
                        let build = BuildInfo::current();
                        settings_row(
                            "Version",
                            format!("Desktop app for the {} channel.", build.channel),
                        )
                        .id("version-row")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _window, cx| this.tap_version(cx)))
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(rgb(theme::MUTED))
                                .child(format!(
                                    "{} · {}",
                                    build.version,
                                    build.channel.as_str()
                                )),
                        )
                    })
                    .child({
                        let build = BuildInfo::current();
                        settings_row("Channel", "Update channel for this build.").child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(rgb(theme::MUTED))
                                .child(build.channel.as_str()),
                        )
                    })
                    .child({
                        let build = BuildInfo::current();
                        settings_row(
                            "Build identity",
                            "Version and build number for this build.",
                        )
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(rgb(theme::MUTED))
                                .child(format!(
                                    "{} (build {})",
                                    build.version, build.build_number
                                )),
                        )
                    })
                    .child(
                        settings_row(
                            "Data folder",
                            "Laps, telemetry clips and local settings for this channel.",
                        )
                        .child(
                            div()
                                .max_w(px(420.))
                                .font_family(theme::MONO)
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED))
                                .child(self.paths.data_dir.display().to_string()),
                        ),
                    )
                    .child(
                        settings_row(
                            "Import library backup",
                            "Merge a LapCraft library backup into this device.",
                        )
                        .id("settings-import-backup")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_import_from_settings(window, cx)
                        }))
                        .child(pill("Open", theme::MINT, theme::tint(0x34d399, 0x26))),
                    )
                    .child(
                        settings_row(
                            "Export library archive",
                            "Export selected laps as a library archive.",
                        )
                        .id("settings-export-archive")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_export_from_settings(window, cx)
                        }))
                        .child(pill("Open", theme::MINT, theme::tint(0x34d399, 0x26))),
                    )
                    .child({
                        let mut row = settings_row("Check for updates", update_description)
                            .id("settings-check-for-updates");
                        if update_show_prompt {
                            row = row.cursor_pointer().on_click(cx.listener(
                                |this, _, window, cx| {
                                    if matches!(
                                        this.update_coordinator.status(),
                                        UpdateStatus::Available
                                    ) && this.overlay.is_none()
                                    {
                                        this.open_overlay(Overlay::UpdatePrompt, window, cx);
                                    }
                                },
                            ));
                        } else if update_can_check {
                            row = row.cursor_pointer().on_click(cx.listener(
                                |this, _, _window, cx| this.check_for_updates_manual(cx),
                            ));
                        }
                        row.child(pill(
                            update_pill_label,
                            update_pill_color,
                            rgb(theme::PANEL_RAISED),
                        ))
                    })
                    .child(
                        settings_row(
                            "Copy diagnostics",
                            "Copy app, lap and cache facts to the clipboard.",
                        )
                        .id("settings-copy-diagnostics")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _window, cx| this.copy_diagnostics(cx)))
                        .child(pill("Copy", theme::MINT, theme::tint(0x34d399, 0x26))),
                    ),
            )
            .child(
                settings_panel("DATA SOURCES")
                    .child(
                        settings_row(
                            "GT GridStats",
                            "Driver profiles, DR/SR ratings, Daily Race and Time Trial data, and the car catalogue.",
                        )
                        .id("settings-data-gridstats")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.open_data_source(GRIDSTATS_URL, cx)
                        }))
                        .child(pill("gt-gridstats.com", theme::MUTED, rgb(theme::PANEL_RAISED))),
                    )
                    .child(
                        settings_row(
                            "Gran Turismo 7",
                            "Official GT7 site and World Series championship schedule.",
                        )
                        .id("settings-data-gt7")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.open_data_source(GRAN_TURISMO_URL, cx)
                        }))
                        .child(pill("gran-turismo.com", theme::MUTED, rgb(theme::PANEL_RAISED))),
                    )
                    .child(
                        settings_row(
                            "Acknowledgements",
                            "LapCraft is GPL-3.0-only. FFmpeg libraries are LGPL 2.1 or later, or GPL 2.0 or later when built with GPL components. Geist and Geist Mono use SIL OFL 1.1. THIRD_PARTY_NOTICES.md ships with the app.",
                        )
                        .id("ack-acknowledgements")
                        .child(pill("Bundled", theme::MUTED, rgb(theme::PANEL_RAISED))),
                    )
                    .child(
                        div()
                            .pb(px(8.))
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED_DIM))
                            .child(
                                "LapCraft is an independent project, not affiliated with GT GridStats, Polyphony Digital or Sony Interactive Entertainment.",
                            ),
                    ),
            )
    }
}

fn expand_home(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

fn current_time_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

fn parse_rfc3339_ms(value: &str) -> Option<i64> {
    let parsed =
        time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).ok()?;
    i64::try_from(parsed.unix_timestamp_nanos() / 1_000_000).ok()
}

fn playback_speed_index(speed: f32) -> usize {
    DEFAULT_PLAYBACK_SPEEDS
        .iter()
        .position(|candidate| (candidate - speed).abs() < 0.01)
        .unwrap_or(1)
}

fn speed_label(speed: f32) -> String {
    if (speed.fract()).abs() < 0.01 {
        format!("{}×", speed.round() as i32)
    } else {
        format!("{speed}×")
    }
}

fn local_offset_seconds() -> i32 {
    local_offset_seconds_at(current_time_ms())
}

#[cfg(unix)]
fn local_offset_seconds_at(ms: i64) -> i32 {
    let timestamp = ms.div_euclid(1_000) as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    let pointer = unsafe { libc::localtime_r(&timestamp, tm.as_mut_ptr()) };
    if pointer.is_null() {
        return 0;
    }
    let tm = unsafe { tm.assume_init() };
    i32::try_from(tm.tm_gmtoff).unwrap_or(0)
}

#[cfg(not(unix))]
fn local_offset_seconds_at(_ms: i64) -> i32 {
    0
}

fn profile_rating_label(profile: &DriverProfile, now_ms: i64) -> Option<String> {
    let offset = profile
        .fetched_at_ms
        .map(local_offset_seconds_at)
        .unwrap_or_else(local_offset_seconds);
    rating_with_age_label(profile, now_ms, offset)
}

fn format_event_timestamp(ms: i64) -> String {
    if ms <= 0 {
        return "Never".to_owned();
    }
    format_event_timestamp_with_offset(ms, local_offset_seconds_at(ms))
}

fn format_event_timestamp_with_offset(ms: i64, offset_seconds: i32) -> String {
    if ms <= 0 {
        return "Never".to_owned();
    }
    let Ok(datetime) = time::OffsetDateTime::from_unix_timestamp(ms / 1_000) else {
        return "Never".to_owned();
    };
    let offset =
        time::UtcOffset::from_whole_seconds(offset_seconds).unwrap_or(time::UtcOffset::UTC);
    let local = datetime.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute()
    )
}

fn format_date(iso: &str) -> String {
    let trimmed = iso.trim();
    if trimmed.len() >= 16 {
        trimmed[..16].replace('T', " ")
    } else {
        trimmed.to_owned()
    }
}

fn format_clock(ms: i32) -> String {
    let ms = ms.max(0);
    let minutes = ms / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{minutes}:{seconds:02}.{millis:03}")
}

fn update_download_path(staging_root: &Path, update: &VerifiedUpdate) -> PathBuf {
    let name = update
        .manifest
        .url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("");
    let name = if name.is_empty() || name == "." || name == ".." {
        "update-download"
    } else {
        name
    };
    staging_root.join(name)
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.2} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{:.0} KB", bytes as f64 / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}

fn panel() -> Div {
    div()
        .bg(rgb(theme::PANEL))
        .border_1()
        .border_color(rgb(theme::BORDER_SOFT))
        .rounded_lg()
}

fn pill(text: &str, fg: u32, bg: gpui::Rgba) -> Div {
    div()
        .px(px(8.))
        .py(px(2.))
        .rounded_md()
        .bg(bg)
        .text_color(rgb(fg))
        .text_size(px(11.))
        .font_family(theme::MONO)
        .font_weight(FontWeight::MEDIUM)
        .child(text.to_owned())
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    _hint: impl Into<SharedString>,
    primary: bool,
) -> gpui::Stateful<Div> {
    let id = id.into();
    let label: SharedString = label.into();
    let bg = if primary {
        rgb(theme::MINT)
    } else {
        rgb(theme::PANEL_RAISED)
    };
    let fg = if primary {
        rgb(0x04130d)
    } else {
        rgb(theme::TEXT)
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(36.))
        .px(px(12.))
        .rounded_md()
        .border_1()
        .border_color(if primary {
            rgb(theme::MINT)
        } else {
            rgb(theme::HAIRLINE)
        })
        .bg(bg)
        .text_color(fg)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|style| style.border_color(rgb(theme::MINT)))
        .child(label)
}

fn bar_row(label: &'static str, fraction: f32, color: u32, value: String) -> Div {
    let width = (fraction.clamp(0.0, 1.0) * 100.0).max(0.0);
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::MUTED_DIM))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::MUTED))
                        .child(value),
                ),
        )
        .child(
            div()
                .h(px(6.))
                .w_full()
                .rounded_full()
                .bg(rgb(theme::BACKGROUND))
                .child(
                    div()
                        .h(px(6.))
                        .w(relative(width / 100.0))
                        .rounded_full()
                        .bg(rgb(color)),
                ),
        )
}

fn meta_item(label: &'static str, value: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED_DIM))
                .child(label),
        )
        .child(
            div()
                .text_size(px(12.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::TEXT))
                .child(value),
        )
}

fn settings_panel(title: &'static str) -> Div {
    panel()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.))
        .px(px(16.))
        .py(px(12.))
        .gap(px(2.))
        .child(
            div()
                .pb(px(6.))
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED_DIM))
                .child(title),
        )
}

fn published_pill_label(status: PublishedStatus) -> Option<&'static str> {
    match status {
        PublishedStatus::PublishedHere => Some("Published"),
        PublishedStatus::PublishedElsewhere => Some("Published by another account"),
        PublishedStatus::NotPublished | PublishedStatus::PublishedSignedOut => None,
    }
}

fn edit_publish_controls(state: PublishedState) -> Option<(&'static str, bool)> {
    let can_publish = state.can(PublishedAction::Publish);
    match state.status() {
        PublishedStatus::PublishedHere => Some(("Published.", false)),
        PublishedStatus::PublishedElsewhere => Some(("Published by another account.", false)),
        PublishedStatus::NotPublished
            if can_publish
                || state.denial(PublishedAction::Publish) == Some(PublishedDenial::SignedOut) =>
        {
            Some(("Only on this device.", can_publish))
        }
        PublishedStatus::NotPublished | PublishedStatus::PublishedSignedOut => None,
    }
}

fn delete_confirmation_text(detail: &str, published: bool) -> String {
    delete_confirmation_text_for(detail, published, false, published)
}

fn delete_confirmation_text_for_state(detail: &str, state: PublishedState) -> String {
    delete_confirmation_text_for(
        detail,
        state.is_published_here(),
        state.is_published_elsewhere(),
        state.has_published_ref(),
    )
}

fn delete_confirmation_text_for(
    detail: &str,
    published_here: bool,
    published_elsewhere: bool,
    published: bool,
) -> String {
    if published_here {
        format!(
            "{detail}. This removes the telemetry, replay clip and metadata from this device. It cannot be undone. It stays in the community until you unpublish it."
        )
    } else if published_elsewhere || published {
        format!(
            "{detail}. This removes the telemetry, replay clip and metadata from this device. It cannot be undone. It stays in the community under the account that published it."
        )
    } else {
        format!(
            "{detail}. This removes the telemetry, replay clip and metadata from this device. It cannot be undone."
        )
    }
}

fn settings_row(title: impl Into<SharedString>, description: impl Into<SharedString>) -> Div {
    let title: SharedString = title.into();
    let description: SharedString = description.into();
    div()
        .py(px(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(14.))
                        .text_color(rgb(theme::TEXT))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(theme::MUTED))
                        .child(description),
                ),
        )
}

fn segment_button(
    id: &'static str,
    label: impl Into<SharedString>,
    active: bool,
) -> gpui::Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .px(px(14.))
        .h(px(32.))
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(if active {
            rgb(theme::MINT)
        } else {
            rgb(theme::HAIRLINE)
        })
        .bg(if active {
            theme::tint(0x34d399, 0x26)
        } else {
            rgb(theme::PANEL_RAISED)
        })
        .text_color(if active {
            rgb(theme::MINT)
        } else {
            rgb(theme::MUTED)
        })
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|style| style.border_color(rgb(theme::MINT)))
        .child(label)
}

impl AppState {
    fn render_compare(&self, compare: &CompareState, cx: &mut Context<Self>) -> Div {
        let primary = &compare.primary;
        let reference = &compare.reference;
        let primary_ms = primary.telemetry_ms();
        let reference_ms = compare.reference_cursor_ms;
        let delta_ms = primary_ms - reference_ms;
        let delta_color = if delta_ms <= 0 {
            theme::MINT
        } else {
            theme::AMBER
        };
        let track_title = if primary.record.track_label.trim().is_empty() {
            "Unknown track".to_owned()
        } else {
            primary.record.track_label.clone()
        };
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        action_button("compare-back", "← Library", "Esc", false)
                            .on_click(cx.listener(|this, _, _window, cx| this.close_compare(cx))),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(26.))
                            .line_height(px(32.))
                            .child("Compare"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(theme::MUTED))
                            .child(format!("{track_title} · primary owns the clock")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(34.))
                            .text_color(rgb(delta_color))
                            .child(format!("Δ {:+.3} s", delta_ms as f32 / 1000.0)),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED_DIM))
                            .child(if compare.alignment.is_some() {
                                "Reference aligned by driven path"
                            } else {
                                "Reference aligned by lap progress"
                            }),
                    ),
            );
        let panes = div()
            .flex()
            .gap(px(10.))
            .child(compare_lap_pane(
                "PRIMARY",
                primary,
                primary_ms,
                theme::CYAN,
                self.settings.imperial_units,
            ))
            .child(compare_lap_pane(
                "REFERENCE",
                reference,
                reference_ms,
                theme::AMBER,
                self.settings.imperial_units,
            ));
        let metric_row = |label: &'static str, pair: &ChartPair| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(34.))
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(rgb(theme::MUTED))
                        .child(label),
                )
                .child(div().flex_1().min_w(px(0.)).child(chart_panel(
                    vec![
                        ChartTrace::new(pair.reference.clone(), theme::AMBER, false),
                        ChartTrace::new(pair.primary.clone(), theme::CYAN, false),
                    ],
                    primary_ms,
                    primary.duration_ms,
                    self.settings.chart_window_seconds,
                    32.0,
                )))
        };
        let charts = panel()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(legend_line("Primary", theme::CYAN))
                    .child(legend_line("Reference", theme::AMBER)),
            )
            .child(if primary.samples.is_empty() {
                empty_chart("No telemetry samples stored for this lap")
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(metric_row("BRK", &compare.charts.brake))
                    .child(metric_row("THR", &compare.charts.throttle))
                    .child(metric_row("SPD", &compare.charts.speed))
                    .child(metric_row("RPM", &compare.charts.rpm))
                    .child(metric_row("GEAR", &compare.charts.gear))
            });
        let reference_cursor_point = reference
            .sample_at(reference_ms)
            .map(|sample| primary.track_point_of(&sample));
        let map = panel()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(13.))
                    .child("Track map"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(div().flex_1().child(track_map_view(
                        primary.visuals.track.clone(),
                        primary.visuals.track_pedal.clone(),
                        compare.reference_track.clone(),
                        primary.map_cursor_at(primary_ms),
                        reference_cursor_point,
                        MapOptions {
                            follow: true,
                            centered_follow: true,
                            track_span: primary.visuals.track_span,
                        },
                        theme::AMBER,
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .w(px(64.))
                            .child(map_legend("Throttle", theme::MINT))
                            .child(map_legend("Brake", theme::RED))
                            .child(map_legend("Reference", theme::AMBER)),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .child(
                div()
                    .id("compare-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .gap(px(10.))
                    .p(px(18.))
                    .overflow_y_scroll()
                    .child(header)
                    .child(panes)
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(div().flex_1().min_w(px(0.)).child(charts))
                            .child(div().w(px(330.)).child(map)),
                    ),
            )
            .child(self.playback_footer(primary, true, cx))
    }

    fn playback_footer(&self, player: &PlayerState, compact: bool, cx: &mut Context<Self>) -> Div {
        let cursor_ms = player.telemetry_ms();
        let has_frames = player.replay.is_some();
        let can_prev = player
            .events
            .iter()
            .any(|event| event.kind == LapEventType::Brake && event.time_ms < cursor_ms - 200);
        let can_next = player
            .events
            .iter()
            .any(|event| event.kind == LapEventType::Brake && event.time_ms > cursor_ms + 200);
        let looping = player
            .replay
            .as_ref()
            .map(|replay| replay.is_looping())
            .unwrap_or(player.looping);
        let mut controls = div()
            .flex()
            .items_center()
            .gap(px(if compact { 6. } else { 8. }));
        if has_frames {
            controls = controls.child(
                transport_step_button("step-back", "−1")
                    .on_click(cx.listener(|this, _, _window, cx| this.step_frames(-1, cx))),
            );
        }
        controls = controls
            .child(
                transport_icon_button(
                    "prev-brake",
                    TransportGlyph::SkipPrevious,
                    false,
                    false,
                    can_prev,
                )
                .on_click(cx.listener(|this, _, _window, cx| this.seek_brake(-1, cx))),
            )
            .child(
                transport_icon_button(
                    "play-button",
                    if player.clock.playing {
                        TransportGlyph::Pause
                    } else {
                        TransportGlyph::Play
                    },
                    true,
                    false,
                    true,
                )
                .on_click(cx.listener(|this, _, _window, cx| this.toggle_playback(cx))),
            )
            .child(
                transport_icon_button(
                    "next-brake",
                    TransportGlyph::SkipNext,
                    false,
                    false,
                    can_next,
                )
                .on_click(cx.listener(|this, _, _window, cx| this.seek_brake(1, cx))),
            );
        if has_frames {
            controls = controls.child(
                transport_step_button("step-forward", "+1")
                    .on_click(cx.listener(|this, _, _window, cx| this.step_frames(1, cx))),
            );
        }
        let ruler = self.playback_ruler("player-ruler", player, compact, cx);
        let loop_button =
            transport_icon_button("loop-button", TransportGlyph::Loop, false, looping, true)
                .on_click(cx.listener(|this, _, _window, cx| this.toggle_loop(cx)));

        if compact {
            let speed_cycle = div()
                .id("speed-button")
                .size(px(38.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
                .font_family(theme::MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(12.))
                .text_color(rgb(theme::TEXT))
                .child(speed_label(player.clock.speed))
                .on_click(cx.listener(|this, _, _window, cx| this.cycle_speed(cx)));
            return div()
                .flex_none()
                .w_full()
                .h(px(48.))
                .px(px(8.))
                .bg(rgb(theme::BACKGROUND))
                .border_t_1()
                .border_color(rgb(theme::HAIRLINE))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(controls)
                .child(div().flex_1().min_w(px(0.)).child(ruler))
                .child(speed_cycle)
                .child(loop_button);
        }

        let speed_index = playback_speed_index(player.clock.speed);
        let speed_stepper = div()
            .id("speed-stepper")
            .h(px(36.))
            .rounded_full()
            .border_1()
            .border_color(rgb(theme::HAIRLINE))
            .flex()
            .items_center()
            .child(
                speed_step_button("speed-down", "−", speed_index > 0)
                    .on_click(cx.listener(|this, _, _window, cx| this.step_playback_speed(-1, cx))),
            )
            .child(
                div()
                    .id("speed-button")
                    .h(px(34.))
                    .min_w(px(42.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(theme::MONO)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(12.))
                    .text_color(rgb(theme::TEXT))
                    .child(speed_label(player.clock.speed)),
            )
            .child(
                speed_step_button(
                    "speed-up",
                    "+",
                    speed_index + 1 < DEFAULT_PLAYBACK_SPEEDS.len(),
                )
                .on_click(cx.listener(|this, _, _window, cx| this.step_playback_speed(1, cx))),
            );
        let zoom_button = div()
            .id("ruler-zoom")
            .h(px(32.))
            .px(px(10.))
            .rounded_full()
            .border_1()
            .border_color(rgb(theme::HAIRLINE))
            .bg(rgb(theme::PANEL_RAISED))
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(theme::MINT)))
            .font_family(theme::MONO)
            .text_size(px(11.))
            .text_color(rgb(theme::MUTED))
            .child(format!("Ruler {:.0}×", 1u32 << player.ruler_zoom.min(2)))
            .on_click(cx.listener(|this, _, _window, cx| this.cycle_ruler_zoom(cx)));
        let readout = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::MUTED))
                    .child("Lap"),
            )
            .child(
                div()
                    .font_family(theme::MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(15.))
                    .text_color(rgb(theme::TEXT))
                    .child(format!(
                        "{} / {}",
                        format_lap_time(player.display_lap_ms()),
                        format_lap_time(player.record.lap_time_ms)
                    )),
            );
        div()
            .flex_none()
            .w_full()
            .px(px(20.))
            .py(px(8.))
            .bg(rgb(theme::BACKGROUND))
            .border_t_1()
            .border_color(rgb(theme::HAIRLINE))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(readout)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(zoom_button)
                            .child(loop_button)
                            .child(speed_stepper),
                    ),
            )
            .child(ruler)
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("Drag to scrub"),
            )
            .child(div().flex().justify_center().child(controls))
    }

    fn playback_ruler(
        &self,
        id: &'static str,
        player: &PlayerState,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let duration = player.duration_ms.max(1);
        let cursor = player.telemetry_ms().clamp(0, duration);
        let zoom = player.ruler_zoom.min(2);
        let span = (duration >> zoom).max(1);
        let start = (cursor - span / 2).clamp(0, (duration - span).max(0));
        let end = start + span;
        let events: Vec<(i32, u32)> = player
            .events
            .iter()
            .map(|event| {
                let color = match event.kind {
                    LapEventType::Brake => theme::RED,
                    LapEventType::Throttle => theme::MINT,
                    LapEventType::Apex => theme::AMBER,
                    LapEventType::Exit => theme::MUTED,
                };
                (event.time_ms, color)
            })
            .collect();
        let data = RulerPaintData {
            duration,
            start_ms: start,
            end_ms: end,
            cursor_ms: cursor,
            events,
            compact,
        };
        div()
            .id(id)
            .w_full()
            .h(px(if compact { 40. } else { 64. }))
            .rounded_lg()
            .bg(theme::tint(theme::PANEL_RAISED, 0x59))
            .border_1()
            .border_color(rgb(theme::BORDER_SOFT))
            .overflow_hidden()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _cx| {
                    this.begin_ruler_drag(event.position.x.as_f32());
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _cx| this.end_ruler_drag()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _cx| this.end_ruler_drag()),
            )
            .on_drag(RulerDragMarker, |_, _, _, cx| cx.new(|_| RulerDragGhost))
            .on_drag_move::<RulerDragMarker>(cx.listener(
                |this, event: &DragMoveEvent<RulerDragMarker>, _, cx| {
                    this.drag_ruler(
                        event.event.position.x.as_f32(),
                        event.bounds.size.width.as_f32(),
                        cx,
                    );
                },
            ))
            .child(canvas(move |_bounds, _window, _cx| data, paint_ruler).size_full())
    }

    fn render_player(
        &self,
        player: &PlayerState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let publish_strip = self.render_publish_status_strip(cx);
        let record = &player.record;
        let current = player.current_sample();
        let imperial = self.settings.imperial_units;
        let track_cursor = player.map_cursor_at(player.telemetry_ms());
        let speed_text = current
            .as_ref()
            .map(|sample| format!("{:.0}", speed_value(sample.speed_mps, imperial)))
            .unwrap_or_else(|| "-".to_owned());
        let gear_text = current
            .as_ref()
            .map(|sample| {
                if sample.gear <= 0 {
                    "N".to_owned()
                } else {
                    sample.gear.to_string()
                }
            })
            .unwrap_or_else(|| "-".to_owned());
        let throttle = current.as_ref().map_or(0, |sample| sample.throttle);
        let brake = current.as_ref().map_or(0, |sample| sample.brake);
        let rpm = current.as_ref().map_or(0.0, |sample| sample.rpm);
        let setup = setup_label(record.tcs, record.brake_balance);
        let has_samples = !player.samples.is_empty();
        let fastest_here = self
            .library
            .iter()
            .filter(|summary| summary.track_key() == crate::app::track_key_of(record))
            .map(|summary| summary.lap_time_ms)
            .min()
            .unwrap_or(record.lap_time_ms);
        let ghost_summary = player.ghost.as_ref().map(|ghost| {
            let delta = record.lap_time_ms - ghost.lap_time_ms;
            format!(
                "Ghost {} {}{:.3}",
                format_lap_time(ghost.lap_time_ms),
                if delta >= 0 { "+" } else { "-" },
                delta.abs() as f32 / 1000.0
            )
        });
        let summary = self
            .library
            .iter()
            .find(|summary| summary.lap_id == player.lap_id);
        let published_state = summary
            .map(|summary| summary.published_state)
            .unwrap_or_default();
        let published_pill = published_pill_label(published_state.status());
        let back_button = div()
            .id("back-to-library")
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(30.))
            .px(px(10.))
            .rounded_md()
            .bg(rgb(theme::PANEL_RAISED))
            .border_1()
            .border_color(rgb(theme::HAIRLINE))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(theme::MINT)))
            .text_color(rgb(theme::MUTED))
            .text_size(px(12.))
            .on_click(cx.listener(|this, _, _window, cx| this.close_player(cx)))
            .child("← Library");
        let header_toggle = action_button(
            "player-header-toggle",
            if player.header_expanded {
                "Collapse"
            } else {
                "Expand"
            },
            "H",
            false,
        )
        .on_click(cx.listener(|this, _, _window, cx| this.toggle_player_header(cx)));
        let pills = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .children(record.tyre.map(|tyre| {
                pill(
                    tyre.label(),
                    theme::TYRE_COLORS[tyre as usize % theme::TYRE_COLORS.len()],
                    theme::tint(0x1a2226, 0x1a),
                )
            }))
            .children(setup.map(|text| pill(&text, theme::MUTED, rgb(theme::PANEL_RAISED))))
            .children(
                player
                    .has_replay
                    .then(|| pill("Replay saved", theme::CYAN, theme::tint(0x38bdf8, 0x26))),
            )
            .children(
                (record.origin == LapOrigin::Fetched)
                    .then(|| pill("Read-only", theme::MUTED_DIM, rgb(theme::PANEL_RAISED))),
            )
            .children(
                published_pill.map(|label| pill(label, theme::CYAN, theme::tint(0x38bdf8, 0x26))),
            )
            .children(
                player
                    .replay
                    .as_ref()
                    .map(|replay| replay.is_looping())
                    .unwrap_or(player.looping)
                    .then(|| pill("Loop", theme::AMBER, theme::tint(0xfbbf24, 0x26))),
            )
            .children(
                ghost_summary
                    .as_deref()
                    .map(|text| pill(text, theme::MUTED, rgb(theme::PANEL_RAISED))),
            );
        let title = if record.track_label.trim().is_empty() {
            "Unknown track".to_owned()
        } else {
            record.track_label.clone()
        };
        let car = self.car_label(record.car_code, &record.car_name);
        let driver = record
            .driver_psn_id
            .clone()
            .unwrap_or_else(|| "No driver".to_owned());
        let header = if player.header_expanded {
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(back_button)
                                .child(header_toggle),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::BLACK)
                                .text_size(px(26.))
                                .line_height(px(32.))
                                .text_color(rgb(theme::TEXT))
                                .child(title),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(12.))
                                .text_color(rgb(theme::MUTED))
                                .child(car)
                                .child("·")
                                .child(driver)
                                .child("·")
                                .child(format_date(&record.captured_at)),
                        )
                        .child(pills)
                        .child(self.render_player_replay_actions(player, window, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(4.))
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .font_weight(FontWeight::BLACK)
                                .text_size(px(38.))
                                .line_height(px(42.))
                                .text_color(rgb(theme::TEXT))
                                .child(format_lap_time(record.lap_time_ms)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(theme::MUTED))
                                .child(
                                    player
                                        .stats
                                        .as_ref()
                                        .map(|stats| lap_stats_line(stats, imperial))
                                        .unwrap_or_else(|| "No telemetry stats".to_owned()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_family(theme::MONO)
                                .text_color(if record.lap_time_ms <= fastest_here {
                                    rgb(theme::MINT)
                                } else {
                                    rgb(theme::MUTED_DIM)
                                })
                                .child(format!("track best {}", format_lap_time(fastest_here))),
                        ),
                )
        } else {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .min_w(px(0.))
                        .child(back_button)
                        .child(header_toggle)
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(17.))
                                .child(format!(
                                    "{title} · {}",
                                    format_lap_time(record.lap_time_ms)
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED))
                                .child(format!("{car} · {driver}")),
                        )
                        .child(pills),
                )
                .child(self.render_player_replay_actions(player, window, cx))
        };

        let fetched_locked = ((record.origin == LapOrigin::Fetched
            || published_state.is_published_here())
            && !player.has_replay)
            .then(|| self.fetch_replay_lock_text(&player.lap_id));
        let video = player_video_panel(player, &self.settings, fetched_locked);

        let charts = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .flex_1()
            .min_w(px(0.))
            .child(
                panel()
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.))
                                    .child("Pedals"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .child(legend_dot("Throttle", theme::MINT))
                                    .child(legend_dot("Brake", theme::RED)),
                            ),
                    )
                    .child(if has_samples {
                        chart_panel(
                            vec![
                                ChartTrace::new(
                                    player.visuals.throttle.clone(),
                                    theme::MINT,
                                    false,
                                ),
                                ChartTrace::new(player.visuals.brake.clone(), theme::RED, false),
                            ],
                            player.telemetry_ms(),
                            player.duration_ms,
                            self.settings.chart_window_seconds,
                            104.0,
                        )
                    } else {
                        empty_chart("No telemetry samples stored for this lap")
                    }),
            )
            .child(
                panel()
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.))
                                    .child("Speed / Gear"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(legend_dot("Gear", theme::AMBER))
                                    .child(
                                        div()
                                            .font_family(theme::MONO)
                                            .text_size(px(12.))
                                            .text_color(rgb(theme::MUTED))
                                            .child(format!(
                                                "{speed_text} {unit}",
                                                unit = speed_unit(imperial)
                                            )),
                                    ),
                            ),
                    )
                    .child(if has_samples {
                        chart_panel(
                            vec![
                                ChartTrace::new(player.visuals.speed.clone(), theme::CYAN, true),
                                ChartTrace::new(player.visuals.gear.clone(), theme::AMBER, false),
                            ],
                            player.telemetry_ms(),
                            player.duration_ms,
                            self.settings.chart_window_seconds,
                            104.0,
                        )
                    } else {
                        empty_chart("No telemetry samples stored for this lap")
                    }),
            );

        let mut readout = panel()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .font_weight(FontWeight::BLACK)
                                    .text_size(px(34.))
                                    .line_height(px(38.))
                                    .text_color(rgb(theme::TEXT))
                                    .child(speed_text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED))
                                    .child(speed_unit(imperial)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(54.))
                            .h(px(54.))
                            .rounded_lg()
                            .bg(rgb(theme::PANEL_RAISED))
                            .border_1()
                            .border_color(rgb(theme::HAIRLINE))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .font_weight(FontWeight::BLACK)
                                    .text_size(px(22.))
                                    .text_color(rgb(theme::AMBER))
                                    .child(gear_text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child("GEAR"),
                            ),
                    ),
            )
            .child(bar_row(
                "Throttle",
                throttle as f32 / 255.0,
                theme::MINT,
                format!("{}%", throttle * 100 / 255),
            ))
            .child(bar_row(
                "Brake",
                brake as f32 / 255.0,
                theme::RED,
                format!("{}%", brake * 100 / 255),
            ))
            .child(bar_row(
                "RPM",
                (rpm / 9000.0).clamp(0.0, 1.0),
                theme::AMBER,
                format!("{rpm:.0}"),
            ))
            .child(
                div().flex().gap(px(8.)).children(
                    [
                        ("FL", current.as_ref().map_or(0.0, |s| s.tyre_temp_fl)),
                        ("FR", current.as_ref().map_or(0.0, |s| s.tyre_temp_fr)),
                        ("RL", current.as_ref().map_or(0.0, |s| s.tyre_temp_rl)),
                        ("RR", current.as_ref().map_or(0.0, |s| s.tyre_temp_rr)),
                    ]
                    .into_iter()
                    .map(|(label, temp)| {
                        let color = tyre_heat_color(temp);
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .py(px(6.))
                            .rounded_md()
                            .bg(rgb(theme::BACKGROUND))
                            .border_1()
                            .border_color(rgb(color))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_family(theme::MONO)
                                    .text_color(rgb(color))
                                    .child(format!("{temp:.0}°")),
                            )
                    }),
                ),
            );
        if player.has_steering() {
            readout = readout.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .pt(px(4.))
                    .border_t_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::MUTED_DIM))
                            .child("STEERING"),
                    )
                    .child(steering_wheel(
                        current.as_ref().and_then(|sample| sample.steering),
                    )),
            );
        }
        readout = readout.child(
            div()
                .flex()
                .justify_between()
                .pt(px(4.))
                .border_t_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .child(meta_item("LAP", record.lap_count.to_string()))
                .child(meta_item("TIME", format_lap_time(record.lap_time_ms)))
                .child(meta_item("SAMPLES", player.samples.len().to_string())),
        );

        let ghost_path = if player.show_ghost {
            player
                .ghost
                .as_ref()
                .map(|ghost| ghost.track.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let map =
            panel()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.))
                                .child("Track map"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    action_button("map-follow", "Follow", "", player.map_follow)
                                        .on_click(cx.listener(|this, _, _window, cx| {
                                            if let Some(player) = this.player.as_mut() {
                                                player.map_follow = !player.map_follow;
                                                cx.notify();
                                            }
                                        })),
                                )
                                .child(
                                    action_button(
                                        "map-ghost",
                                        "Ghost",
                                        "",
                                        player.show_ghost && !ghost_path.is_empty(),
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _window, cx| this.toggle_player_ghost(cx),
                                    )),
                                )
                                .child(action_button("map-reset", "Reset", "", false).on_click(
                                    cx.listener(|this, _, _window, cx| this.reset_map_view(cx)),
                                )),
                        ),
                )
                .child(if has_samples {
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(div().flex_1().child(track_map_view(
                            player.visuals.track.clone(),
                            player.visuals.track_pedal.clone(),
                            ghost_path,
                            track_cursor,
                            None,
                            MapOptions {
                                follow: player.map_follow,
                                centered_follow: false,
                                track_span: player.visuals.track_span,
                            },
                            theme::MUTED,
                        )))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(6.))
                                .w(px(64.))
                                .child(map_legend("Throttle", theme::MINT))
                                .child(map_legend("Brake", theme::RED))
                                .child(map_legend("Ghost", theme::MUTED)),
                        )
                } else {
                    empty_chart("No position samples")
                });

        let mut side = div()
            .w(px(330.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(readout)
            .child(map);
        if let Some(error) = player.replay_error.as_ref() {
            side = side.child(
                panel().p(px(10.)).child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme::AMBER))
                        .child(error.clone()),
                ),
            );
        }

        let left = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(video)
            .child(charts);
        let body = div()
            .flex()
            .gap(px(12.))
            .flex_1()
            .min_h(px(0.))
            .child(left)
            .child(side);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_h(px(0.))
            .child(
                div()
                    .id("player-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .gap(px(10.))
                    .p(px(18.))
                    .overflow_y_scroll()
                    .child(header)
                    .children(publish_strip)
                    .child(body),
            )
            .child(self.playback_footer(player, false, cx))
    }

    fn onboarding_hint(&self, step: OnboardingStep) -> (&'static str, Option<String>) {
        match step {
            OnboardingStep::Welcome => ("Two sample Suzuka laps are ready in Library.", None),
            OnboardingStep::OpenLap => ("Open selected lap", Some(mod_shortcut("K"))),
            OnboardingStep::Player => ("Click Compare with to pick a reference.", None),
            OnboardingStep::ComparePick => ("Click it or press Enter.", None),
            OnboardingStep::Compare => ("Primary is cyan. Reference is amber.", None),
            OnboardingStep::Record => ("Set the PS5 address in Settings first.", None),
            OnboardingStep::Community => ("Unpublish removes the server copy.", None),
            OnboardingStep::Settings => ("Analytics stays off until you turn it on.", None),
            OnboardingStep::CommandPalette => ("Open Commands", Some(mod_shortcut("K"))),
        }
    }

    fn onboarding_target(&self, step: OnboardingStep, width: f32, height: f32) -> OnboardingRect {
        let sidebar_tab = |section: Section| {
            let index = Section::ALL
                .iter()
                .position(|item| *item == section)
                .unwrap_or(0);
            OnboardingRect {
                x: 16.0,
                y: 16.0 + index as f32 * 46.0,
                w: 188.0,
                h: 42.0,
            }
        };
        let row_width = (width - 268.0).max(220.0);
        match step {
            OnboardingStep::Welcome => OnboardingRect {
                x: 244.0,
                y: 156.0,
                w: row_width,
                h: 124.0,
            },
            OnboardingStep::OpenLap => OnboardingRect {
                x: 244.0,
                y: 156.0,
                w: row_width,
                h: 60.0,
            },
            OnboardingStep::ComparePick => OnboardingRect {
                x: 244.0,
                y: 193.0,
                w: row_width,
                h: 60.0,
            },
            OnboardingStep::Player => OnboardingRect {
                x: 366.0,
                y: 160.0,
                w: 112.0,
                h: 36.0,
            },
            OnboardingStep::Compare => OnboardingRect {
                x: 240.0,
                y: 64.0,
                w: 122.0,
                h: 40.0,
            },
            OnboardingStep::Record => sidebar_tab(Section::Record),
            OnboardingStep::Community => sidebar_tab(Section::Community),
            OnboardingStep::Settings => sidebar_tab(Section::Settings),
            OnboardingStep::CommandPalette => OnboardingRect {
                x: 14.0,
                y: height - 100.0,
                w: 192.0,
                h: 38.0,
            },
        }
    }

    fn onboarding_layout(
        &self,
        step: OnboardingStep,
        width: f32,
        height: f32,
    ) -> (OnboardingRect, f32, f32, OnboardingSide) {
        let target = self.onboarding_target(step, width, height);
        let max_card_x = (width - ONBOARDING_CARD_WIDTH - 12.0).max(12.0);
        let max_card_y = (height - ONBOARDING_CARD_HEIGHT - 12.0).max(12.0);
        let right_side = |x: f32, y: f32| {
            (
                x.clamp(12.0, max_card_x),
                y.clamp(12.0, max_card_y),
                OnboardingSide::Left,
            )
        };
        let below = |x: f32, y: f32| {
            (
                x.clamp(12.0, max_card_x),
                y.clamp(12.0, max_card_y),
                OnboardingSide::Top,
            )
        };
        let (card_x, card_y, side) = match step {
            OnboardingStep::Welcome | OnboardingStep::OpenLap | OnboardingStep::ComparePick => {
                below(
                    target.center_x() - ONBOARDING_CARD_WIDTH / 2.0,
                    target.bottom() + 58.0,
                )
            }
            OnboardingStep::Player => below(target.x - 24.0, target.bottom() + 58.0),
            OnboardingStep::Compare => right_side(target.right() + 50.0, target.center_y() - 40.0),
            OnboardingStep::Record | OnboardingStep::Community | OnboardingStep::Settings => {
                right_side(target.right() + 60.0, target.center_y() - 64.0)
            }
            OnboardingStep::CommandPalette => {
                right_side(target.right() + 58.0, target.center_y() - 100.0)
            }
        };
        (target, card_x, card_y, side)
    }

    fn render_onboarding(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(step) = self.onboarding_step else {
            return div();
        };
        let viewport = window.viewport_size();
        let width = viewport.width.as_f32();
        let height = viewport.height.as_f32();
        let (target, card_left, card_top, side) = self.onboarding_layout(step, width, height);
        let spot = target.expand(4.0);
        let card_right = card_left + ONBOARDING_CARD_WIDTH;
        let scrim_color = theme::tint(0x05080a, 0xa6);
        let scrim = |x: f32, y: f32, w: f32, h: f32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w.max(0.0)))
                .h(px(h.max(0.0)))
                .bg(scrim_color)
                .occlude()
        };
        let scrim_parts = div()
            .absolute()
            .inset_0()
            .child(scrim(0.0, 0.0, width, spot.y))
            .child(scrim(0.0, spot.bottom(), width, height - spot.bottom()))
            .child(scrim(0.0, spot.y, spot.x, spot.h))
            .child(scrim(spot.right(), spot.y, width - spot.right(), spot.h));
        let (arrow_start, target_point) = match side {
            OnboardingSide::Left => {
                let tail_y = target
                    .center_y()
                    .clamp(card_top + 32.0, card_top + ONBOARDING_CARD_HEIGHT - 32.0);
                (
                    (card_left - 8.0, tail_y),
                    (
                        spot.right() + 2.0,
                        tail_y.clamp(spot.y + 6.0, spot.bottom() - 6.0),
                    ),
                )
            }
            OnboardingSide::Top => {
                let tail_x = target.center_x().clamp(card_left + 28.0, card_right - 28.0);
                (
                    (tail_x, card_top - 8.0),
                    (
                        tail_x.clamp(spot.x + 8.0, spot.right() - 8.0),
                        spot.bottom() + 2.0,
                    ),
                )
            }
        };
        let arrow = div().absolute().inset_0().child(
            canvas(
                move |bounds, _window, _cx| (bounds, arrow_start, target_point),
                |_bounds, data, window, _cx| {
                    let (bounds, start, target) = data;
                    let to_point =
                        |x: f32, y: f32| point(bounds.left() + px(x), bounds.top() + px(y));
                    let dx = target.0 - start.0;
                    let dy = target.1 - start.1;
                    let length = dx.hypot(dy);
                    if length < 8.0 {
                        return;
                    }
                    let ux = dx / length;
                    let uy = dy / length;
                    let perp = (-uy, ux);
                    let head_length = 12.0;
                    let head_half_width = 6.0;
                    let shaft_end = (
                        target.0 - ux * (head_length * 0.65),
                        target.1 - uy * (head_length * 0.65),
                    );
                    let ink = theme::tint(0xe8edf2, 0xf2);
                    let mut shaft = PathBuilder::stroke(px(0.)).with_style(
                        gpui::PathStyle::Stroke(gpui::StrokeOptions {
                            line_width: 2.5,
                            line_cap: gpui::LineCap::Round,
                            line_join: gpui::LineJoin::Round,
                            miter_limit: 4.0,
                        }),
                    );
                    shaft.move_to(to_point(start.0, start.1));
                    shaft.line_to(to_point(shaft_end.0, shaft_end.1));
                    if let Ok(path) = shaft.build() {
                        window.paint_path(path, ink);
                    }
                    let base = (target.0 - ux * head_length, target.1 - uy * head_length);
                    let mut head = PathBuilder::fill();
                    head.move_to(to_point(target.0, target.1));
                    head.line_to(to_point(
                        base.0 + perp.0 * head_half_width,
                        base.1 + perp.1 * head_half_width,
                    ));
                    head.line_to(to_point(
                        base.0 - perp.0 * head_half_width,
                        base.1 - perp.1 * head_half_width,
                    ));
                    head.close();
                    if let Ok(path) = head.build() {
                        window.paint_path(path, ink);
                    }
                },
            )
            .size_full(),
        );
        let (hint_text, hint_keys) = self.onboarding_hint(step);
        let progress = div().flex().items_center().gap(px(4.)).children(
            OnboardingStep::ORDER
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let active = *item == step;
                    let done = index < step.index();
                    div().w(px(12.)).h(px(3.)).rounded_full().bg(if active {
                        rgb(theme::MINT)
                    } else if done {
                        theme::tint(theme::MINT, 0x66)
                    } else {
                        rgb(theme::HAIRLINE)
                    })
                }),
        );
        let keycap = hint_keys.map(|keys| {
            div()
                .flex()
                .items_center()
                .h(px(22.))
                .px(px(7.))
                .rounded_md()
                .border_1()
                .border_color(theme::tint(theme::MINT, 0x55))
                .bg(rgb(theme::PANEL))
                .font_family(theme::MONO)
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme::MINT))
                .child(keys)
        });
        let hint = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(10.))
            .py(px(8.))
            .rounded_md()
            .bg(theme::tint(0x34d399, 0x16))
            .children(keycap)
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(rgb(theme::TEXT))
                    .child(hint_text),
            );
        let skip = div()
            .id("onboarding-skip")
            .flex()
            .items_center()
            .h(px(32.))
            .px(px(10.))
            .rounded_md()
            .cursor_pointer()
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(12.))
            .text_color(rgb(theme::MUTED_DIM))
            .hover(|style| style.bg(rgb(theme::PANEL)).text_color(rgb(theme::TEXT)))
            .on_click(cx.listener(|this, _, window, cx| this.skip_onboarding(window, cx)))
            .child("Skip tour");
        let controls = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(skip)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .children(step.previous().map(|_| {
                        action_button("onboarding-back", "Back", "", false).on_click(
                            cx.listener(|this, _, window, cx| this.onboarding_back(window, cx)),
                        )
                    }))
                    .children((!step.requires_action() && step.next().is_some()).then(|| {
                        action_button("onboarding-next", "Next", "", true).on_click(
                            cx.listener(|this, _, window, cx| this.onboarding_next(window, cx)),
                        )
                    })),
            );
        let card = div()
            .id("onboarding-card")
            .track_focus(&self.overlay_handle)
            .absolute()
            .left(px(card_left))
            .top(px(card_top))
            .w(px(ONBOARDING_CARD_WIDTH))
            .occlude()
            .p(px(18.))
            .rounded(px(16.))
            .bg(rgb(theme::PANEL_RAISED))
            .border_1()
            .border_color(theme::tint(theme::MINT, 0x66))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(20.), theme::tint(0x000000, 0xb3).into())
                    .blur_radius(px(48.))
                    .spread_radius(px(0.)),
            ])
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .line_height(px(22.))
                            .child(step.title()),
                    )
                    .child(progress),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(rgb(theme::MUTED))
                    .child(step.body()),
            )
            .child(hint)
            .child(controls);
        let blocker =
            (!step.requires_action()).then(|| div().absolute().inset_0().occlude().child(div()));
        let mut layer = div().absolute().inset_0().child(scrim_parts);
        if let Some(blocker) = blocker {
            layer = layer.child(blocker);
        }
        layer.child(arrow).child(card)
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let query = self.palette_field.read(cx).content().to_owned();
        let commands = filter_palette(&query);
        let selected = if commands.is_empty() {
            0
        } else {
            self.palette_selected.min(commands.len() - 1)
        };
        let rows = if commands.is_empty() {
            div()
                .p(px(14.))
                .text_color(rgb(theme::MUTED))
                .text_size(px(13.))
                .child("No matching commands")
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(commands.iter().enumerate().map(|(index, command)| {
                    let command = *command;
                    let is_selected = index == selected;
                    let unavailable = self.palette_command_unavailable(command);
                    div()
                        .id(("palette-row", index))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.))
                        .h(px(32.))
                        .rounded_md()
                        .bg(if is_selected {
                            theme::tint(0x34d399, 0x26)
                        } else {
                            rgba(0x00000000)
                        })
                        .text_color(if unavailable.is_some() {
                            rgb(theme::MUTED_DIM)
                        } else if is_selected {
                            rgb(theme::MINT)
                        } else {
                            rgb(theme::TEXT)
                        })
                        .text_size(px(13.))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.run_palette_command(command, window, cx)
                        }))
                        .child(command.label())
                        .child(if let Some(reason) = unavailable {
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(theme::MUTED))
                                .child(reason)
                        } else if is_selected {
                            div()
                                .text_size(px(11.))
                                .font_family(theme::MONO)
                                .text_color(rgb(theme::MINT))
                                .child("↵")
                        } else {
                            div()
                        })
                }))
        };
        overlay_shell("palette-overlay")
            .child(self.palette_field.clone())
            .child(rows)
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("↑↓ move · Enter run · Esc close"),
            )
    }

    fn render_help(&self) -> gpui::Stateful<Div> {
        let modifier = secondary_modifier();
        let shift = shift_modifier();
        overlay_shell("help-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child("Keyboard shortcuts"),
            )
            .child(shortcut_row(
                format!("{modifier}1  {modifier}2  {modifier}3  {modifier}4"),
                "Library, Community, Record or Settings",
            ))
            .child(shortcut_row(format!("{modifier}K"), "Command palette"))
            .child(shortcut_row("F1 or ?", "Shortcut help"))
            .child(shortcut_row(
                "Palette: Check for updates",
                "Run a manual update check",
            ))
            .child(shortcut_row(
                format!("Tab / {shift}Tab"),
                "Move focus",
            ))
            .child(shortcut_row(
                "↑ ↓  ·  Enter",
                "Select and open a lap, or open Record from first run",
            ))
            .child(shortcut_row(
                "/  ·  S  ·  I",
                "Search, sort or import a backup",
            ))
            .child(shortcut_row("Delete", "Delete the selected lap"))
            .child(shortcut_row(
                "C  ·  L",
                "Connect or disconnect, capture or cancel a lap",
            ))
            .child(shortcut_row(
                "Space  ·  ← →",
                "Play or pause, step one frame or 0.1 s",
            ))
            .child(shortcut_row(
                format!("{shift}← →  ·  Home / End"),
                "Step 1 s, jump to start or end",
            ))
            .child(shortcut_row(
                format!("V  ·  O  ·  N / {shift}N"),
                "Playback speed, loop, next or previous brake point",
            ))
            .child(shortcut_row(
                "H  ·  G  ·  Z  ·  X",
                "Header, ghost, ruler zoom, reset map",
            ))
            .child(shortcut_row(
                "K  ·  B  ·  Esc",
                "Compare laps, back to library, close",
            ))
            .child(shortcut_row(
                format!("E  ·  {modifier}E  ·  {modifier}{shift}X"),
                "Edit lap, export library archive, export CSV",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}T  ·  {modifier}{shift}C  ·  {modifier}{shift}B  ·  {modifier}{shift}E"),
                "In edit lap: tyre, TCS, brake balance, event kind",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}V  ·  {modifier}{shift}D"),
                "In edit lap: cycle event or driver suggestion",
            ))
            .child(shortcut_row(
                format!("U  ·  {shift}H"),
                "Imperial units, telemetry HUD",
            ))
            .child(shortcut_row(
                format!("{shift}E  ·  {shift}R"),
                "Toggle event tags, refresh events",
            ))
            .child(shortcut_row(
                format!("{shift}V  ·  {shift}W"),
                "Default playback speed, chart window",
            ))
            .child(shortcut_row(
                format!("{shift}A  ·  {shift}G"),
                "Open lap details after capture, library grouping",
            ))
            .child(shortcut_row(
                format!("{shift}P  ·  {shift}O  ·  {shift}F"),
                "Save owner PSN, remove owner profile, refresh owner profile",
            ))
            .child(shortcut_row(
                format!("{shift}K  ·  {shift}C  ·  {shift}U"),
                "Save GridStats key, clear GridStats key, refresh stale profiles",
            ))
            .child(shortcut_row(
                format!("{shift}S  ·  {shift}Z  ·  {shift}Y  ·  {shift}M"),
                "Select next or previous saved profile, refresh or remove selected",
            ))
            .child(shortcut_row(
                format!("{shift}J  ·  {shift}D"),
                "Analytics internal, copy diagnostics",
            ))
            .child(shortcut_row(
                format!("{shift}I  ·  {shift}X"),
                "Import or export library archive from settings",
            ))
            .child(shortcut_row(
                format!("{shift}L  ·  {shift}T"),
                "Open GT GridStats or Gran Turismo 7",
            ))
            .child(shortcut_row(
                format!("{modifier}2  ·  Y"),
                "Community, browse or Yours",
            ))
            .child(shortcut_row(
                format!("/  ·  {modifier}{shift}F  ·  {modifier}{shift}K"),
                "Community search, kind filter, sort",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}R  ·  {modifier}{shift}M"),
                "Retry Community browse, load more",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}I  ·  {modifier}{shift}O"),
                "Sign in to Community, sign out",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}P  ·  {modifier}{shift}U  ·  {modifier}{shift}L"),
                "Publish, upload replay, unpublish",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}W  ·  {modifier}{shift}J"),
                "Download fetched replay, remove fetched lap",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}Y  ·  {modifier}{shift}G  ·  {modifier}{shift}N"),
                "Settings sync, usage analytics, sync settings now",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}H  ·  {modifier}{shift}Z  ·  {modifier}{shift}Q"),
                "Auto-publish, cancel publish or replay job or download",
            ))
            .child(shortcut_row(
                format!("{modifier}{shift}2"),
                "Send a new community sign in code",
            ))
            .child(
                div()
                    .pt(px(6.))
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("Single-key shortcuts do not fire while typing in a field."),
            )
    }

    fn render_auto_publish_prompt(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        overlay_shell("auto-publish-prompt-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child("Auto publish?"),
            )
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child(
                        "Publish new laps you drove and upload their replays automatically while you are signed in. Laps without a track or driver stay local. You can change this in Settings.",
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .pt(px(6.))
                    .child(
                        action_button("auto-publish-prompt-not-now", "Not now", "Esc", false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.settings.auto_publish_prompt_shown = true;
                                this.settings.auto_publish_prompt_pending = false;
                                this.save_settings(cx);
                                this.close_overlay(window, cx);
                            })),
                    )
                    .child(
                        action_button("auto-publish-prompt-turn-on", "Turn on", "↵", true)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.settings.auto_publish = true;
                                this.settings.auto_publish_prompt_shown = true;
                                this.settings.auto_publish_prompt_pending = false;
                                this.save_settings(cx);
                                this.close_overlay(window, cx);
                                this.set_notice(
                                    "Auto-publish on for laps you own",
                                    NoticeKind::Info,
                                );
                            })),
                    ),
            )
    }

    fn render_update_prompt(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let Some(update) = self.update_coordinator.offer() else {
            return overlay_shell("empty-overlay").hidden();
        };
        let status = self.update_coordinator.status().clone();
        let version = update.version.clone();
        let notes = update.notes.trim().to_owned();
        let channel = self.update_environment.build.channel;
        let title = match status {
            UpdateStatus::Downloading { .. } => "Downloading update",
            UpdateStatus::Installing => "Installing update",
            _ => "Update available",
        };
        let mut panel = overlay_shell("update-prompt-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child(title),
            )
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .child(format!("Version {version} for the {channel} channel.")),
            );
        match status {
            UpdateStatus::Available => {
                let notes_text = if notes.is_empty() {
                    "No release notes were provided.".to_owned()
                } else {
                    notes
                };
                panel = panel
                    .child(
                        div()
                            .text_color(rgb(theme::TEXT))
                            .text_size(px(13.))
                            .child(notes_text),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .pt(px(6.))
                            .child(
                                action_button("update-later", "Later", "Esc", false).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.later_update(window, cx)
                                    }),
                                ),
                            )
                            .child(
                                action_button("update-install", "Install", "↵", true).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.accept_update(window, cx)
                                    }),
                                ),
                            ),
                    );
            }
            UpdateStatus::Downloading { downloaded, total } => {
                let fraction = total
                    .filter(|total| *total > 0)
                    .map_or(0.0, |total| downloaded as f32 / total as f32);
                let value = match total {
                    Some(total) => {
                        format!("{} / {}", format_bytes(downloaded), format_bytes(total))
                    }
                    None => format_bytes(downloaded),
                };
                panel = panel
                    .child(bar_row("Downloaded", fraction, theme::MINT, value))
                    .child(div().flex().justify_end().gap(px(8.)).pt(px(6.)).child(
                        action_button("update-cancel", "Cancel", "Esc", false).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.cancel_update_download(window, cx)
                            }),
                        ),
                    ));
            }
            UpdateStatus::Installing => {
                panel = panel.child(
                    div()
                        .text_color(rgb(theme::MUTED))
                        .text_size(px(13.))
                        .child("LapCraft will restart when the update finishes installing."),
                );
            }
            _ => {}
        }
        panel
    }

    fn render_quit_warning(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let Some(kind) = self.quit_warning else {
            return overlay_shell("empty-overlay").hidden();
        };
        overlay_shell("quit-warning-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child(kind.title()),
            )
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .child(kind.copy()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .pt(px(6.))
                    .child(
                        action_button("cancel-quit-warning", "Cancel", "Esc", false).on_click(
                            cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                        ),
                    )
                    .child(
                        action_button("confirm-quit-warning", kind.confirm_label(), "↵", true)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_quit_warning(window, cx)
                            })),
                    ),
            )
    }

    fn render_confirm_delete(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let summary = self
            .pending_delete
            .as_ref()
            .and_then(|id| self.library.iter().find(|summary| &summary.lap_id == id));
        let detail = summary
            .map(|summary| {
                format!(
                    "{} · {} · {}",
                    format_lap_time(summary.lap_time_ms),
                    summary.track_label,
                    summary.car_name
                )
            })
            .unwrap_or_else(|| "this lap".to_owned());
        let message = match summary {
            Some(summary) => delete_confirmation_text_for_state(&detail, summary.published_state),
            None => delete_confirmation_text(&detail, false),
        };
        overlay_shell("confirm-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child("Delete lap?"),
            )
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .child(message),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .pt(px(6.))
                    .child(
                        action_button("cancel-delete", "Cancel", "Esc", false).on_click(
                            cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                        ),
                    )
                    .child(
                        action_button("confirm-delete", "Delete lap", "↵", true)
                            .on_click(cx.listener(|this, _, _window, cx| this.confirm_delete(cx))),
                    ),
            )
    }

    fn render_remove_profile(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let label = self
            .pending_remove_psn
            .as_deref()
            .and_then(|psn| self.profile_book.profile(psn))
            .map(|profile| profile.nickname.clone())
            .or_else(|| self.pending_remove_psn.clone())
            .unwrap_or_else(|| "this profile".to_owned());
        overlay_shell("remove-profile-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child(format!("Remove {label}?")),
            )
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .child("Laps keep the PSN ID; only the cached profile is deleted."),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .pt(px(6.))
                    .child(
                        action_button("keep-profile", "Keep", "Esc", false).on_click(
                            cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                        ),
                    )
                    .child(
                        action_button("confirm-remove-profile", "Remove", "↵", true).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.confirm_remove_profile(window, cx)
                            }),
                        ),
                    ),
            )
    }

    fn delete_from_edit(&mut self, lap_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay(window, cx);
        self.pending_delete = Some(lap_id);
        self.overlay_focus.push(None);
        self.overlay = Some(Overlay::ConfirmDelete);
        window.focus(&self.overlay_handle, cx);
        cx.notify();
    }

    fn render_edit_lap(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let Some(lap_id) = self.edit_lap_id.clone() else {
            return overlay_shell("empty-overlay").hidden();
        };
        let Some(summary) = self
            .library
            .iter()
            .find(|summary| summary.lap_id == lap_id)
            .cloned()
        else {
            return overlay_shell("edit-overlay")
                .child(div().text_size(px(13.)).child("Lap not found"));
        };
        let tyre_label = self
            .edit_tyre
            .map_or("Not set".to_owned(), |tyre| tyre.label().to_owned());
        let tcs_label = self.edit_tcs.map_or("Not set".to_owned(), |value| {
            if value == 0 {
                "Off".to_owned()
            } else {
                value.to_string()
            }
        });
        let brake_label = self
            .edit_brake_balance
            .map_or("Not set".to_owned(), |value| {
                if value > 0 {
                    format!("+{value}")
                } else {
                    value.to_string()
                }
            });
        let kind_label = self.edit_event_kind.label();
        let pending = summary.replay_pending;
        let has_replay = summary.has_replay;
        let total_bytes = summary.telemetry_bytes + summary.video_bytes + summary.pending_bytes;
        let replay_label = if has_replay {
            "Replace replay"
        } else if pending {
            "Resume replay sync"
        } else {
            "Add replay"
        };
        let pick_id = lap_id.clone();
        let remove_id = lap_id.clone();
        let delete_id = lap_id.clone();
        let mut modal = overlay_shell("edit-overlay")
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .child("Edit lap"),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(rgb(theme::MINT))
                            .child(format_lap_time(summary.lap_time_ms)),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child(format!(
                        "{} · {} · {}",
                        if summary.track_label.trim().is_empty() {
                            "Unknown track"
                        } else {
                            summary.track_label.as_str()
                        },
                        format_date(&summary.created_at),
                        format_bytes(total_bytes)
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::MUTED_DIM))
                            .child("TRACK"),
                    )
                    .child(self.edit_track_field.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::MUTED_DIM))
                            .child("DRIVER PSN"),
                    )
                    .child(self.edit_driver_field.clone())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child(format!(
                                        "Saved profiles: {}",
                                        self.edit_driver_suggestions.len()
                                    )),
                            )
                            .child(
                                action_button(
                                    "edit-driver-suggestion",
                                    "Cycle driver suggestion",
                                    mod_shift_shortcut("D"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.cycle_edit_driver_suggestion(window, cx)
                                    },
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::MUTED_DIM))
                            .child("EVENT"),
                    )
                    .child(self.edit_event_field.clone())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child(format!(
                                        "Event suggestions: {}",
                                        self.edit_event_suggestions.len()
                                    )),
                            )
                            .child(
                                action_button(
                                    "edit-event-suggestion",
                                    "Cycle event suggestion",
                                    mod_shift_shortcut("V"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.cycle_edit_event_suggestion(window, cx)
                                    },
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        action_button(
                            "edit-tyre",
                            format!("Tyre: {tyre_label}"),
                            mod_shift_shortcut("T"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _window, cx| this.cycle_edit_tyre(cx))),
                    )
                    .child(
                        action_button(
                            "edit-tcs",
                            format!("TCS: {tcs_label}"),
                            mod_shift_shortcut("C"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _window, cx| this.cycle_edit_tcs(cx))),
                    )
                    .child(
                        action_button(
                            "edit-brake",
                            format!("Brake balance: {brake_label}"),
                            mod_shift_shortcut("B"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _window, cx| this.cycle_edit_brake(cx))),
                    )
                    .child(
                        action_button(
                            "edit-event-kind",
                            format!("Event kind: {kind_label}"),
                            mod_shift_shortcut("E"),
                            false,
                        )
                        .on_click(
                            cx.listener(|this, _, _window, cx| this.cycle_edit_event_kind(cx)),
                        ),
                    ),
            )
            .child({
                let published_state = summary.published_state;
                if let Some((status, can_publish)) = edit_publish_controls(published_state) {
                    let publish_id = lap_id.clone();
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family(theme::MONO)
                                        .text_color(rgb(theme::MUTED_DIM))
                                        .child("PUBLISHED"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(
                                            if published_state.is_published_here()
                                                || published_state.is_published_elsewhere()
                                            {
                                                theme::TEXT
                                            } else {
                                                theme::MUTED
                                            },
                                        ))
                                        .child(status),
                                ),
                        )
                        .children(can_publish.then(|| {
                            action_button("edit-publish", "Publish", "", false).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.request_publish_lap(&publish_id, window, cx)
                                }),
                            )
                        }))
                } else {
                    div()
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        action_button("edit-replay", replay_label, "", false).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.close_overlay(window, cx);
                                let has_replay = this
                                    .library
                                    .iter()
                                    .find(|summary| summary.lap_id == pick_id)
                                    .is_some_and(|summary| summary.has_replay);
                                if this.lap_has_pending(&pick_id) && !has_replay {
                                    this.resume_replay_for_lap(&pick_id, cx);
                                } else {
                                    this.pick_replay_source_for_lap(&pick_id, window, cx);
                                }
                            }),
                        ),
                    )
                    .children(has_replay.then(|| {
                        action_button("edit-remove-replay", "Remove replay", "", false).on_click(
                            cx.listener(move |this, _, _window, cx| {
                                this.remove_replay_for_lap(&remove_id, cx)
                            }),
                        )
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme::MUTED_DIM))
                            .child(format!(
                                "Telemetry {} · Replay {} · Pending {}",
                                format_bytes(summary.telemetry_bytes),
                                format_bytes(summary.video_bytes),
                                format_bytes(summary.pending_bytes)
                            )),
                    )
                    .child(
                        action_button("edit-export-csv", "Export CSV", "", false).on_click(
                            cx.listener({
                                let csv_id = lap_id.clone();
                                move |this, _, window, cx| {
                                    this.close_overlay(window, cx);
                                    this.export_lap_csv(&csv_id, window, cx);
                                }
                            }),
                        ),
                    ),
            );
        if self.settings.developer_tools {
            let reencoding = self
                .reencode_job
                .as_ref()
                .is_some_and(|_| self.reencode_lap_id.as_deref() == Some(lap_id.as_str()));
            let message = self.reencode_message.clone().unwrap_or_else(|| {
                if has_replay {
                    "Rebuilds the clip with a 0.1 s keyframe interval so exact frame seeking is cheap."
                        .to_owned()
                } else {
                    "Attach a replay clip before re-encoding.".to_owned()
                }
            });
            let mut developer = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(10.))
                .rounded_md()
                .bg(rgb(theme::BACKGROUND))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::MUTED_DIM))
                        .child("DEVELOPER"),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(if self.reencode_result == Some(false) {
                            theme::RED
                        } else {
                            theme::MUTED
                        }))
                        .child(message),
                );
            if reencoding {
                let progress = if self.reencode_progress > 0.0 {
                    format!("Re-encoding {:.0}%", self.reencode_progress * 100.0)
                } else {
                    "Re-encoding...".to_owned()
                };
                developer = developer.child(
                    div()
                        .text_size(px(11.))
                        .font_family(theme::MONO)
                        .text_color(rgb(theme::AMBER))
                        .child(progress),
                );
            } else {
                developer = developer.child(
                    action_button("edit-reencode", "Re-encode clip", "", false)
                        .on_click(cx.listener(|this, _, _window, cx| this.start_edit_reencode(cx))),
                );
            }
            modal = modal.child(developer);
        }
        if let Some(strip) = self.render_publish_status_strip(cx) {
            modal = modal.child(strip);
        }
        modal.child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    action_button("edit-delete", "Delete lap", "", false).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.delete_from_edit(delete_id.clone(), window, cx)
                        },
                    )),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            action_button("edit-cancel", "Close", "Esc", false).on_click(
                                cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                            ),
                        )
                        .child(
                            action_button("edit-save", "Save details", "↵", true).on_click(
                                cx.listener(|this, _, _window, cx| {
                                    this.commit_edit_lap(cx);
                                }),
                            ),
                        ),
                ),
        )
    }

    fn render_export_archive(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let laps: Vec<LapSummary> = self
            .library
            .iter()
            .filter(|summary| summary.origin != LapOrigin::Fetched)
            .cloned()
            .collect();
        let selected_bytes: u64 = laps
            .iter()
            .filter(|summary| self.export_selected.contains(&summary.lap_id))
            .map(|summary| summary.telemetry_bytes + summary.video_bytes + summary.pending_bytes)
            .sum();
        let all_selected = !laps.is_empty()
            && laps
                .iter()
                .all(|lap| self.export_selected.contains(&lap.lap_id));
        let rows: Vec<_> = laps
            .iter()
            .enumerate()
            .map(|(index, summary)| {
                let checked = self.export_selected.contains(&summary.lap_id);
                let focused = index == self.export_selected_index;
                let lap_id = summary.lap_id.clone();
                let bytes = summary.telemetry_bytes + summary.video_bytes + summary.pending_bytes;
                div()
                    .id(("export-row", index))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(46.))
                    .px(px(10.))
                    .rounded_md()
                    .border_1()
                    .border_color(if focused {
                        theme::tint(0x34d399, 0x66)
                    } else {
                        rgba(0x00000000)
                    })
                    .bg(if focused {
                        rgb(theme::PANEL_RAISED)
                    } else {
                        rgb(theme::BACKGROUND)
                    })
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.export_selected_index = index;
                        this.toggle_export_lap(&lap_id, cx);
                    }))
                    .child(
                        div()
                            .w(px(16.))
                            .h(px(16.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(if checked {
                                theme::MINT
                            } else {
                                theme::MUTED_DIM
                            }))
                            .bg(if checked {
                                rgb(theme::MINT)
                            } else {
                                rgb(theme::BACKGROUND)
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(13.))
                                    .child(format!(
                                        "{} · {}",
                                        if summary.track_label.trim().is_empty() {
                                            "Unknown track"
                                        } else {
                                            summary.track_label.as_str()
                                        },
                                        format_lap_time(summary.lap_time_ms)
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(theme::MUTED_DIM))
                                    .child(format!(
                                        "{} · {}",
                                        format_date(&summary.created_at),
                                        format_bytes(bytes)
                                    )),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        overlay_shell("export-overlay")
            .track_focus(&self.overlay_handle)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .child("Export laps"),
                    )
                    .child(
                        action_button(
                            "export-toggle-all",
                            if all_selected { "Clear" } else { "Select all" },
                            if all_selected {
                                mod_shift_shortcut("A")
                            } else {
                                mod_shortcut("A")
                            },
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _, _window, cx| {
                                if all_selected {
                                    this.clear_export_selection(cx);
                                } else {
                                    this.select_all_export_laps(cx);
                                }
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child(format!(
                        "{} of {} selected · approx {}",
                        self.export_selected.len(),
                        laps.len(),
                        format_bytes(selected_bytes)
                    )),
            )
            .child(
                div()
                    .id("export-list")
                    .max_h(px(300.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(rows),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap(px(8.))
                    .pt(px(4.))
                    .child(div())
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                action_button("export-cancel", "Cancel", "Esc", false).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.close_overlay(window, cx)
                                    }),
                                ),
                            )
                            .child(
                                action_button(
                                    "export-run",
                                    "Export archive",
                                    mod_shortcut("S"),
                                    true,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| this.start_export_archive(window, cx),
                                )),
                            ),
                    ),
            )
    }

    fn render_import(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        overlay_shell("import-overlay")
            .child(div().font_weight(FontWeight::BOLD).text_size(px(18.)).child("Import library backup"))
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child("Choose a library backup exported from LapCraft on Android. Import merges laps and skips ids that already exist on this device."),
            )
            .child(self.import_field.clone())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(11.)
                            )
                            .text_color(rgb(theme::MUTED_DIM))
                            .child("Tip: drag the backup into Terminal and copy its path. ~ expands to your home folder."),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                action_button("cancel-import", "Cancel", "Esc", false)
                                    .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                            )
                            .child(
                                action_button("run-import", "Import", "↵", true)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let path = this.import_field.read(cx).content().to_owned();
                                        this.submit_import_path(&path, window, cx);
                                    })),
                            ),
                    ),
            )
    }
}

impl Render for AppState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlay_open = self.overlay.is_some();
        for (index, handle) in self.nav_handles.iter_mut().enumerate() {
            *handle = handle
                .clone()
                .tab_index((index + 1) as isize)
                .tab_stop(!overlay_open);
        }
        let show_search =
            !overlay_open && self.player.is_none() && self.section == Section::Library;
        let show_settings =
            !overlay_open && self.player.is_none() && self.section == Section::Settings;
        let show_community_search = !overlay_open
            && self.player.is_none()
            && self.section == Section::Community
            && self.community_signed_in();
        let show_account_fields = !overlay_open
            && self.player.is_none()
            && (((self.section == Section::Community) || (self.section == Section::Settings))
                && !self.community_signed_in());
        let show_import = self.overlay == Some(Overlay::ImportArchive);
        let show_palette = self.overlay == Some(Overlay::Palette);
        let show_edit = self.overlay == Some(Overlay::EditLap);
        self.search_field
            .update(cx, |field, _| field.set_tab_stop(show_search));
        self.ps5_field
            .update(cx, |field, _| field.set_tab_stop(show_settings));
        self.owner_field
            .update(cx, |field, _| field.set_tab_stop(show_settings));
        self.gridstats_field
            .update(cx, |field, _| field.set_tab_stop(show_settings));
        self.import_field
            .update(cx, |field, _| field.set_tab_stop(show_import));
        self.palette_field
            .update(cx, |field, _| field.set_tab_stop(show_palette));
        self.edit_track_field
            .update(cx, |field, _| field.set_tab_stop(show_edit));
        self.edit_driver_field
            .update(cx, |field, _| field.set_tab_stop(show_edit));
        self.edit_event_field
            .update(cx, |field, _| field.set_tab_stop(show_edit));
        self.community_search_field
            .update(cx, |field, _| field.set_tab_stop(show_community_search));
        self.community_email_field
            .update(cx, |field, _| field.set_tab_stop(show_account_fields));
        self.community_code_field.update(cx, |field, _| {
            field.set_tab_stop(show_account_fields && self.community.email_sent)
        });

        let content = if self.replay_screen.is_some() {
            self.render_replay_screen(cx)
        } else if let Some(compare) = self.compare.as_ref() {
            self.render_compare(compare, cx)
        } else if let Some(player) = self.player.as_ref() {
            self.render_player(player, window, cx)
        } else {
            match self.section {
                Section::Library => self.render_library(window, cx),
                Section::Community => self.render_community(window, cx),
                Section::Record => self.render_record(cx),
                Section::Settings => div()
                    .flex()
                    .flex_1()
                    .w_full()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .child(self.render_settings(cx)),
            }
        };

        let mut root = div()
            .id("lapcraft-root")
            .key_context("Shell")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_select_library))
            .on_action(cx.listener(Self::on_select_community))
            .on_action(cx.listener(Self::on_select_record))
            .on_action(cx.listener(Self::on_select_settings))
            .on_action(cx.listener(Self::on_toggle_community_tab))
            .on_action(cx.listener(Self::on_cycle_community_kind))
            .on_action(cx.listener(Self::on_cycle_community_sort))
            .on_action(cx.listener(Self::on_community_sign_in))
            .on_action(cx.listener(Self::on_community_sign_out))
            .on_action(cx.listener(Self::on_retry_community))
            .on_action(cx.listener(Self::on_load_more_community))
            .on_action(cx.listener(Self::on_publish_selected))
            .on_action(cx.listener(Self::on_upload_replay_selected))
            .on_action(cx.listener(Self::on_unpublish_selected))
            .on_action(cx.listener(Self::on_download_replay_selected))
            .on_action(cx.listener(Self::on_remove_fetched_selected))
            .on_action(cx.listener(Self::on_toggle_settings_sync))
            .on_action(cx.listener(Self::on_toggle_analytics_consent))
            .on_action(cx.listener(Self::on_toggle_auto_publish))
            .on_action(cx.listener(Self::on_cancel_upload))
            .on_action(cx.listener(Self::on_cancel_download))
            .on_action(cx.listener(Self::on_resend_community_code))
            .on_action(cx.listener(Self::on_sync_settings_now))
            .on_action(cx.listener(Self::on_open_palette))
            .on_action(cx.listener(Self::on_open_help))
            .on_action(cx.listener(Self::on_close_top))
            .on_action(cx.listener(Self::on_focus_next))
            .on_action(cx.listener(Self::on_focus_prev))
            .on_action(cx.listener(Self::on_primary))
            .on_action(cx.listener(Self::on_text_primary))
            .on_action(cx.listener(Self::on_text_nav_prev))
            .on_action(cx.listener(Self::on_text_nav_next))
            .on_action(cx.listener(Self::on_library_up))
            .on_action(cx.listener(Self::on_library_down))
            .on_action(cx.listener(Self::on_cycle_sort))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_request_delete))
            .on_action(cx.listener(Self::on_import_backup))
            .on_action(cx.listener(Self::on_back_to_library))
            .on_action(cx.listener(Self::on_toggle_play))
            .on_action(cx.listener(Self::on_step_back))
            .on_action(cx.listener(Self::on_step_forward))
            .on_action(cx.listener(Self::on_big_step_back))
            .on_action(cx.listener(Self::on_big_step_forward))
            .on_action(cx.listener(Self::on_seek_start))
            .on_action(cx.listener(Self::on_seek_end))
            .on_action(cx.listener(Self::on_cycle_speed))
            .on_action(cx.listener(Self::on_toggle_loop))
            .on_action(cx.listener(Self::on_previous_brake))
            .on_action(cx.listener(Self::on_next_brake))
            .on_action(cx.listener(Self::on_toggle_header))
            .on_action(cx.listener(Self::on_toggle_ghost))
            .on_action(cx.listener(Self::on_cycle_ruler_zoom))
            .on_action(cx.listener(Self::on_reset_map_view))
            .on_action(cx.listener(Self::on_compare_library))
            .on_action(cx.listener(Self::on_edit_lap))
            .on_action(cx.listener(Self::on_cycle_edit_tyre))
            .on_action(cx.listener(Self::on_cycle_edit_tcs))
            .on_action(cx.listener(Self::on_cycle_edit_brake))
            .on_action(cx.listener(Self::on_cycle_edit_event_kind))
            .on_action(cx.listener(Self::on_cycle_edit_event_suggestion))
            .on_action(cx.listener(Self::on_cycle_edit_driver_suggestion))
            .on_action(cx.listener(Self::on_save_edit))
            .on_action(cx.listener(Self::on_export_library))
            .on_action(cx.listener(Self::on_export_csv))
            .on_action(cx.listener(Self::on_select_all_laps))
            .on_action(cx.listener(Self::on_clear_export_selection))
            .on_action(cx.listener(Self::on_toggle_developer_tools))
            .on_action(cx.listener(Self::on_record_connect))
            .on_action(cx.listener(Self::on_record_capture))
            .on_action(cx.listener(Self::on_replay_import))
            .on_action(cx.listener(Self::on_replay_retry))
            .on_action(cx.listener(Self::on_replay_manual))
            .on_action(cx.listener(Self::on_replay_review))
            .on_action(cx.listener(Self::on_replay_advanced))
            .on_action(cx.listener(Self::on_replay_preset))
            .on_action(cx.listener(Self::on_replay_resolution))
            .on_action(cx.listener(Self::on_replay_codec))
            .on_action(cx.listener(Self::on_replay_keyframes))
            .on_action(cx.listener(Self::on_replay_audio))
            .on_action(cx.listener(Self::on_replay_discard))
            .on_action(cx.listener(Self::on_replay_save))
            .on_action(cx.listener(Self::on_toggle_units))
            .on_action(cx.listener(Self::on_toggle_hud))
            .on_action(cx.listener(Self::on_toggle_event_tags))
            .on_action(cx.listener(Self::on_refresh_events))
            .on_action(cx.listener(Self::on_save_owner_psn))
            .on_action(cx.listener(Self::on_clear_owner_profile))
            .on_action(cx.listener(Self::on_refresh_owner_profile))
            .on_action(cx.listener(Self::on_save_gridstats_key))
            .on_action(cx.listener(Self::on_clear_gridstats_key))
            .on_action(cx.listener(Self::on_refresh_stale_profiles))
            .on_action(cx.listener(Self::on_select_next_saved_profile))
            .on_action(cx.listener(Self::on_select_previous_saved_profile))
            .on_action(cx.listener(Self::on_refresh_selected_saved_profile))
            .on_action(cx.listener(Self::on_remove_selected_saved_profile))
            .on_action(cx.listener(Self::on_cycle_default_speed))
            .on_action(cx.listener(Self::on_cycle_chart_window))
            .on_action(cx.listener(Self::on_toggle_open_edit_after_capture))
            .on_action(cx.listener(Self::on_cycle_library_grouping))
            .on_action(cx.listener(Self::on_copy_diagnostics))
            .on_action(cx.listener(Self::on_import_archives_from_settings))
            .on_action(cx.listener(Self::on_export_archive_from_settings))
            .on_action(cx.listener(Self::on_toggle_analytics_internal))
            .on_action(cx.listener(Self::on_open_gridstats))
            .on_action(cx.listener(Self::on_open_gran_turismo))
            .on_action(cx.listener(Self::on_check_for_updates))
            .on_action(cx.listener(Self::on_focus_window))
            .on_action(cx.listener(Self::on_quit))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_dropped_paths(paths, window, cx)
            }))
            .relative()
            .flex()
            .size_full()
            .bg(rgb(theme::BACKGROUND))
            .text_color(rgb(theme::TEXT))
            .font_family(theme::FONT)
            .text_size(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .size_full()
                    .child(self.render_sidebar(window, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .bg(rgb(theme::BACKGROUND))
                            .child(content),
                    ),
            );

        match self.overlay {
            Some(Overlay::Palette) => root = root.child(overlay_frame(self.render_palette(cx))),
            Some(Overlay::Help) => root = root.child(overlay_frame(self.render_help())),
            Some(Overlay::Onboarding) => root = root.child(self.render_onboarding(window, cx)),
            Some(Overlay::ConfirmDelete) => {
                root = root.child(overlay_frame(self.render_confirm_delete(cx)))
            }
            Some(Overlay::ImportArchive) => {
                root = root.child(overlay_frame(self.render_import(cx)))
            }
            Some(Overlay::EditLap) => root = root.child(overlay_frame(self.render_edit_lap(cx))),
            Some(Overlay::ExportArchive) => {
                root = root.child(overlay_frame(self.render_export_archive(cx)))
            }
            Some(Overlay::RemoveProfile) => {
                root = root.child(overlay_frame(self.render_remove_profile(cx)))
            }
            Some(Overlay::QuitWarning) => {
                root = root.child(overlay_frame(self.render_quit_warning(cx)))
            }
            Some(Overlay::PublishLap) => {
                root = root.child(overlay_frame(self.render_publish_lap(cx)))
            }
            Some(Overlay::FetchLap) => root = root.child(overlay_frame(self.render_fetch_lap(cx))),
            Some(Overlay::ConfirmUnpublish) => {
                root = root.child(overlay_frame(self.render_confirm_unpublish(cx)))
            }
            Some(Overlay::ConfirmRemoveFetched) => {
                root = root.child(overlay_frame(self.render_confirm_remove_fetched(cx)))
            }
            Some(Overlay::AutoPublishPrompt) => {
                root = root.child(overlay_frame(self.render_auto_publish_prompt(cx)))
            }
            Some(Overlay::UpdatePrompt) => {
                root = root.child(overlay_frame(self.render_update_prompt(cx)))
            }
            Some(Overlay::PhoneTransfer) => {
                root = root.child(overlay_frame(self.render_phone_transfer(cx)))
            }
            Some(Overlay::ReceivedClip) => {
                root = root.child(overlay_frame(self.render_received_clip(cx)))
            }
            None => {}
        }

        if let Some(notice) = &self.notice {
            let color = match notice.kind {
                NoticeKind::Info => theme::CYAN,
                NoticeKind::Success => theme::MINT,
                NoticeKind::Error => theme::RED,
            };
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(24.))
                    .right(px(24.))
                    .max_w(px(440.))
                    .occlude()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(14.))
                            .py(px(10.))
                            .rounded_lg()
                            .bg(rgb(theme::PANEL_RAISED))
                            .border_1()
                            .border_color(theme::tint(color, 0x66))
                            .child(
                                div()
                                    .w(px(8.))
                                    .h(px(8.))
                                    .flex_none()
                                    .rounded_full()
                                    .bg(rgb(color)),
                            )
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .text_size(px(13.))
                                    .text_color(rgb(theme::TEXT))
                                    .child(notice.text.clone()),
                            ),
                    ),
            );
        }
        root
    }
}

#[derive(Clone, Copy)]
enum TransportGlyph {
    Play,
    Pause,
    SkipPrevious,
    SkipNext,
    Loop,
}

fn transport_icon_button(
    id: &'static str,
    glyph: TransportGlyph,
    primary: bool,
    active: bool,
    enabled: bool,
) -> gpui::Stateful<Div> {
    let size = if primary { 44. } else { 36. };
    let icon_px = if primary { 24. } else { 20. };
    let bg = if primary {
        rgb(theme::MINT)
    } else if active {
        rgb(0x0b3b2c)
    } else {
        rgb(theme::PANEL_RAISED)
    };
    let fg = if primary {
        0x04130d
    } else if active {
        theme::MINT
    } else {
        theme::TEXT
    };
    let border = if primary || active {
        theme::MINT
    } else {
        theme::HAIRLINE
    };
    div()
        .id(id)
        .size(px(size))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(rgb(border))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .opacity(if enabled { 1.0 } else { 0.4 })
        .hover(|style| style.border_color(rgb(theme::MINT)))
        .child(
            canvas(
                move |bounds, _window, _cx| (bounds, glyph, fg, icon_px),
                |_bounds, data, window, _cx| {
                    let (bounds, glyph, color, icon_px) = data;
                    paint_transport_glyph(bounds, window, glyph, color, icon_px);
                },
            )
            .size_full(),
        )
}

fn transport_step_button(id: &'static str, text: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .size(px(36.))
        .rounded_full()
        .border_1()
        .border_color(rgb(theme::HAIRLINE))
        .bg(rgb(theme::PANEL_RAISED))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.border_color(rgb(theme::MINT)))
        .font_family(theme::MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(11.))
        .text_color(rgb(theme::TEXT))
        .child(text)
}

fn speed_step_button(id: &'static str, text: &'static str, enabled: bool) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .size(px(34.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .opacity(if enabled { 1.0 } else { 0.4 })
        .hover(|style| style.bg(rgb(theme::PANEL_RAISED)))
        .text_size(px(15.))
        .text_color(rgb(theme::TEXT))
        .child(text)
}

fn paint_transport_glyph(
    bounds: Bounds<Pixels>,
    window: &mut Window,
    glyph: TransportGlyph,
    color: u32,
    icon_px: f32,
) {
    let width = bounds.size.width.as_f32().max(1.0);
    let height = bounds.size.height.as_f32().max(1.0);
    let icon = icon_px.min(width).min(height);
    let origin_x = bounds.left().as_f32() + (width - icon) / 2.0;
    let origin_y = bounds.top().as_f32() + (height - icon) / 2.0;
    let unit = icon / 24.0;
    let p = |x: f32, y: f32| point(px(origin_x + x * unit), px(origin_y + y * unit));
    let fill_color = rgb(color);
    match glyph {
        TransportGlyph::Play => {
            let mut path = PathBuilder::fill();
            path.move_to(p(8.0, 5.0));
            path.line_to(p(19.0, 12.0));
            path.line_to(p(8.0, 19.0));
            path.line_to(p(8.0, 5.0));
            if let Ok(path) = path.build() {
                window.paint_path(path, fill_color);
            }
        }
        TransportGlyph::Pause => {
            for (x0, x1) in [(6.0, 10.0), (14.0, 18.0)] {
                window.paint_quad(fill(
                    Bounds::from_corners(p(x0, 5.0), p(x1, 19.0)),
                    fill_color,
                ));
            }
        }
        TransportGlyph::SkipPrevious => {
            window.paint_quad(fill(
                Bounds::from_corners(p(5.5, 6.0), p(7.5, 18.0)),
                fill_color,
            ));
            let mut path = PathBuilder::fill();
            path.move_to(p(9.5, 12.0));
            path.line_to(p(18.0, 6.0));
            path.line_to(p(18.0, 18.0));
            path.line_to(p(9.5, 12.0));
            if let Ok(path) = path.build() {
                window.paint_path(path, fill_color);
            }
        }
        TransportGlyph::SkipNext => {
            let mut path = PathBuilder::fill();
            path.move_to(p(6.0, 6.0));
            path.line_to(p(14.5, 12.0));
            path.line_to(p(6.0, 18.0));
            path.line_to(p(6.0, 6.0));
            if let Ok(path) = path.build() {
                window.paint_path(path, fill_color);
            }
            window.paint_quad(fill(
                Bounds::from_corners(p(16.5, 6.0), p(18.5, 18.0)),
                fill_color,
            ));
        }
        TransportGlyph::Loop => {
            let center = (12.0, 12.5);
            let radius = 7.0;
            let start = -std::f32::consts::FRAC_PI_3;
            let sweep = std::f32::consts::TAU * 0.82;
            let mut path = PathBuilder::stroke(px(unit * 1.9));
            for index in 0..=24 {
                let angle = start + sweep * index as f32 / 24.0;
                let point = p(
                    center.0 + angle.cos() * radius,
                    center.1 + angle.sin() * radius,
                );
                if index == 0 {
                    path.move_to(point);
                } else {
                    path.line_to(point);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, fill_color);
            }
            let end_angle = start + sweep;
            let end_x = center.0 + end_angle.cos() * radius;
            let end_y = center.1 + end_angle.sin() * radius;
            let tangent_x = -end_angle.sin();
            let tangent_y = end_angle.cos();
            let normal_x = end_angle.cos();
            let normal_y = end_angle.sin();
            let mut head = PathBuilder::fill();
            head.move_to(p(end_x + tangent_x * 3.4, end_y + tangent_y * 3.4));
            head.line_to(p(
                end_x - tangent_x * 1.2 + normal_x * 2.6,
                end_y - tangent_y * 1.2 + normal_y * 2.6,
            ));
            head.line_to(p(
                end_x - tangent_x * 1.2 - normal_x * 2.6,
                end_y - tangent_y * 1.2 - normal_y * 2.6,
            ));
            head.line_to(p(end_x + tangent_x * 3.4, end_y + tangent_y * 3.4));
            if let Ok(path) = head.build() {
                window.paint_path(path, fill_color);
            }
        }
    }
}

fn format_ruler_label(ms: i32) -> String {
    let tenths = (ms.max(0) + 50) / 100;
    let minutes = tenths / 600;
    let seconds = (tenths % 600) / 10;
    format!("{minutes}:{seconds:02}.{}", tenths % 10)
}

fn paint_dot(window: &mut Window, x: f32, y: f32, radius: f32, color: u32) {
    let mut path = PathBuilder::fill();
    for index in 0..=14 {
        let angle = std::f32::consts::TAU * index as f32 / 14.0;
        let point = point(px(x + angle.cos() * radius), px(y + angle.sin() * radius));
        if index == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, rgb(color));
    }
}

fn paint_ruler(bounds: Bounds<Pixels>, data: RulerPaintData, window: &mut Window, cx: &mut App) {
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let left = bounds.left().as_f32();
    let right = bounds.right().as_f32();
    let top = bounds.top().as_f32();
    let bottom = bounds.bottom().as_f32();
    let baseline = bottom - if data.compact { 20.0 } else { 24.0 };
    let needle_top = top + if data.compact { 4.0 } else { 6.0 };
    let span = (data.end_ms - data.start_ms).max(1) as f32;
    let px_per_ms = width / span;

    let step_options = [33, 66, 100, 250, 500, 1000, 2000, 5000, 10000, 30000, 60000];
    let min_step_ms = (span / width * 8.0).max(RULER_FRAME_MS as f32);
    let step_ms = step_options
        .iter()
        .copied()
        .find(|step| *step as f32 >= min_step_ms)
        .unwrap_or(60000);
    let major_every = if step_ms as f32 * 5.0 * px_per_ms >= 48.0 {
        5
    } else {
        10
    };
    let first_index = (data.start_ms as f64 / step_ms as f64).ceil() as i64;
    let last_index = (data.end_ms as f64 / step_ms as f64).floor() as i64;
    let label_style = window.text_style();
    let label_font = label_style.font();
    let label_color: gpui::Hsla = rgb(theme::MUTED).into();
    for index in first_index..=last_index {
        let time = index * step_ms as i64;
        if time < data.start_ms as i64 || time > data.end_ms as i64 {
            continue;
        }
        let x = left + (time as i32 - data.start_ms) as f32 * px_per_ms;
        if x < left || x > right {
            continue;
        }
        let major = index % major_every == 0;
        let mid = index % (major_every / 2).max(1) == 0;
        let tick = if major {
            if data.compact { 18.0 } else { 26.0 }
        } else if mid {
            if data.compact { 13.0 } else { 18.0 }
        } else if data.compact {
            9.0
        } else {
            12.0
        };
        let color = if major {
            theme::tint(theme::MUTED, 0xb3)
        } else if mid {
            theme::tint(theme::MUTED, 0x80)
        } else {
            theme::tint(theme::MUTED, 0x4d)
        };
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(baseline - tick)), size(px(1.), px(tick))),
            color,
        ));
        if major {
            let label = format_ruler_label(time as i32);
            let text: SharedString = label.into();
            let run = TextRun {
                len: text.len(),
                font: label_font.clone(),
                color: label_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(text, px(9.), &[run], None);
            let label_x = (x - line.width().as_f32() / 2.0).clamp(
                left + 4.0,
                (right - line.width().as_f32() - 4.0).max(left + 4.0),
            );
            let _ = line.paint(
                point(px(label_x), px(baseline + 4.0)),
                px(10.),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }

    window.paint_quad(fill(
        Bounds::new(point(px(left), px(baseline)), size(px(width), px(1.))),
        theme::tint(theme::MUTED, 0x66),
    ));

    for (time_ms, color) in &data.events {
        if *time_ms < data.start_ms || *time_ms > data.end_ms {
            continue;
        }
        let x = left + (*time_ms - data.start_ms) as f32 * px_per_ms;
        if x < left || x > right {
            continue;
        }
        paint_dot(window, x, top + 5.0, 2.5, *color);
    }

    let cursor_x = left + ((data.cursor_ms - data.start_ms) as f32 * px_per_ms).clamp(0.0, width);
    window.paint_quad(fill(
        Bounds::new(
            point(px(cursor_x), px(needle_top)),
            size(px(2.), px((baseline - needle_top).max(1.0))),
        ),
        rgb(theme::MINT),
    ));
    let mut needle = PathBuilder::fill();
    needle.move_to(point(px(cursor_x - 5.0), px(needle_top)));
    needle.line_to(point(px(cursor_x + 5.0), px(needle_top)));
    needle.line_to(point(px(cursor_x), px(needle_top + 6.0)));
    needle.line_to(point(px(cursor_x - 5.0), px(needle_top)));
    if let Ok(path) = needle.build() {
        window.paint_path(path, rgb(theme::MINT));
    }

    let progress_height = if data.compact { 3.0 } else { 4.0 };
    let track_top = bottom - progress_height;
    window.paint_quad(fill(
        Bounds::new(
            point(px(left), px(track_top)),
            size(px(width), px(progress_height)),
        ),
        theme::tint(theme::MUTED, 0x40),
    ));
    let progress = (data.cursor_ms as f32 / data.duration.max(1) as f32).clamp(0.0, 1.0);
    if progress > 0.0 {
        window.paint_quad(fill(
            Bounds::new(
                point(px(left), px(track_top)),
                size(px(width * progress), px(progress_height)),
            ),
            theme::tint(theme::MINT, 0xbf),
        ));
    }
}

fn chart_window_series(
    series: &[(f32, f32)],
    cursor_ms: i32,
    duration_ms: i32,
    window_seconds: i32,
) -> Vec<(f32, f32)> {
    let half_ms = i64::from(window_seconds.max(1)) * 1000;
    let cursor = i64::from(cursor_ms);
    let from = cursor - half_ms;
    let to = cursor + half_ms;
    let span = (to - from).max(1) as f32;
    let duration = f64::from(duration_ms.max(1));
    series
        .iter()
        .filter_map(|&(fraction, y)| {
            let time_ms = (f64::from(fraction) * duration).round() as i64;
            if time_ms < from || time_ms > to {
                return None;
            }
            Some((((time_ms - from) as f32 / span).clamp(0.0, 1.0), y))
        })
        .collect()
}

#[derive(Clone)]
struct ChartTrace {
    series: Vec<(f32, f32)>,
    color: u32,
    filled: bool,
}

impl ChartTrace {
    fn new(series: Vec<(f32, f32)>, color: u32, filled: bool) -> Self {
        Self {
            series,
            color,
            filled,
        }
    }
}

fn chart_tint(color: u32) -> gpui::Rgba {
    match color {
        theme::CYAN => theme::tint(0x38bdf8, 0x20),
        theme::RED => theme::tint(0xf43f5e, 0x20),
        theme::AMBER => theme::tint(0xfbbf24, 0x20),
        _ => theme::tint(0x34d399, 0x20),
    }
}

fn chart_panel(
    traces: Vec<ChartTrace>,
    cursor_ms: i32,
    duration_ms: i32,
    window_seconds: i32,
    panel_height: f32,
) -> Div {
    let traces: Vec<ChartTrace> = traces
        .into_iter()
        .map(|trace| ChartTrace {
            series: chart_window_series(&trace.series, cursor_ms, duration_ms, window_seconds),
            ..trace
        })
        .collect();
    let cursor = 0.5f32;
    div()
        .w_full()
        .h(px(panel_height))
        .rounded_md()
        .bg(rgb(theme::BACKGROUND))
        .border_1()
        .border_color(rgb(theme::BORDER_SOFT))
        .child(
            canvas(
                move |bounds, _window, _cx| (bounds, traces, cursor),
                |_bounds, data, window, _cx| {
                    let (bounds, traces, cursor) = data;
                    let width = bounds.size.width.as_f32();
                    let height = bounds.size.height.as_f32();
                    if height >= 80.0 {
                        for step in 1..4 {
                            let y = bounds.top() + px(height * step as f32 / 4.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left(), y),
                                    size(bounds.size.width, px(1.)),
                                ),
                                rgb(theme::BORDER_SOFT),
                            ));
                        }
                    }
                    for trace in &traces {
                        let series = &trace.series;
                        if series.len() < 2 {
                            continue;
                        }
                        if trace.filled {
                            let mut fill_builder = PathBuilder::fill();
                            let first = series[0];
                            fill_builder.move_to(point(
                                bounds.left() + px(first.0 * width),
                                bounds.bottom(),
                            ));
                            for (x, y) in series {
                                fill_builder.line_to(point(
                                    bounds.left() + px(x * width),
                                    bounds.bottom() - px(y * height),
                                ));
                            }
                            let last = series[series.len() - 1];
                            fill_builder.line_to(point(
                                bounds.left() + px(last.0 * width),
                                bounds.bottom(),
                            ));
                            fill_builder.close();
                            if let Ok(path) = fill_builder.build() {
                                window.paint_path(path, chart_tint(trace.color));
                            }
                        }
                        let mut stroke = PathBuilder::stroke(px(2.));
                        for (index, (x, y)) in series.iter().enumerate() {
                            let px_point = point(
                                bounds.left() + px(x * width),
                                bounds.bottom() - px((y * height).clamp(0.0, height)),
                            );
                            if index == 0 {
                                stroke.move_to(px_point);
                            } else {
                                stroke.line_to(px_point);
                            }
                        }
                        if let Ok(path) = stroke.build() {
                            window.paint_path(path, rgb(trace.color));
                        }
                    }
                    let cursor_x = bounds.left() + px(cursor.clamp(0.0, 1.0) * width);
                    window.paint_quad(fill(
                        Bounds::new(
                            point(cursor_x, bounds.top()),
                            size(px(1.5), bounds.size.height),
                        ),
                        rgb(theme::TEXT),
                    ));
                },
            )
            .size_full(),
        )
}

fn compare_lap_pane(
    label: &'static str,
    player: &PlayerState,
    cursor_ms: i32,
    accent: u32,
    imperial: bool,
) -> Div {
    let sample = player.sample_at(cursor_ms);
    let speed = sample
        .as_ref()
        .map(|sample| {
            format!(
                "{:.0} {}",
                speed_value(sample.speed_mps, imperial),
                speed_unit(imperial)
            )
        })
        .unwrap_or_else(|| "-".to_owned());
    let gear = sample
        .as_ref()
        .map(|sample| {
            if sample.gear <= 0 {
                "N".to_owned()
            } else {
                sample.gear.to_string()
            }
        })
        .unwrap_or_else(|| "-".to_owned());
    let throttle = sample.as_ref().map_or(0, |sample| sample.throttle);
    let brake = sample.as_ref().map_or(0, |sample| sample.brake);
    let clip_ms = player.lap_clock.clip_ms(cursor_ms);
    let display_lap_ms = player
        .lap_clock
        .lap_ms(clip_ms)
        .clamp(0, player.record.lap_time_ms.max(0));
    let video = if let Some(image) = player.replay_frame.as_ref() {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                img(ImageSource::Render(Arc::clone(image)))
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
    } else if let Some(error) = player.replay_error.as_ref() {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .p(px(14.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::AMBER))
                    .child("Replay unavailable"),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED))
                    .child(error.clone()),
            )
    } else {
        div()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.))
            .text_color(rgb(theme::MUTED))
            .child(if player.has_replay {
                "Loading replay"
            } else {
                "No replay clip"
            })
    };
    panel()
        .flex_1()
        .min_w(px(0.))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(pill(label, accent, theme::tint(0x1a2226, 0x1a)))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.))
                                .child(
                                    player
                                        .record
                                        .driver_psn_id
                                        .clone()
                                        .unwrap_or_else(|| "No driver".to_owned()),
                                ),
                        ),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(accent))
                        .child(format_lap_time(player.record.lap_time_ms)),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(220.))
                .rounded_md()
                .bg(rgb(0x020406))
                .border_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .child(video),
        )
        .child(
            div()
                .grid()
                .grid_cols(4)
                .gap(px(6.))
                .child(compare_metric("LAP", format_clock(display_lap_ms), accent))
                .child(compare_metric("SPEED", speed, theme::TEXT))
                .child(compare_metric("GEAR", gear, theme::TEXT))
                .child(compare_metric(
                    "BRAKE",
                    format!("{}%", brake * 100 / 255),
                    theme::RED,
                )),
        )
        .child(bar_row(
            "Throttle",
            throttle as f32 / 255.0,
            theme::MINT,
            format!("{}%", throttle * 100 / 255),
        ))
        .child(bar_row(
            "Brake",
            brake as f32 / 255.0,
            theme::RED,
            format!("{}%", brake * 100 / 255),
        ))
}

fn compare_metric(label: &'static str, value: String, color: u32) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .p(px(7.))
        .rounded_md()
        .bg(rgb(theme::BACKGROUND))
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED_DIM))
                .child(label),
        )
        .child(
            div()
                .font_family(theme::MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(11.))
                .text_color(rgb(color))
                .child(value),
        )
}

fn player_video_panel(
    player: &PlayerState,
    settings: &Settings,
    fetched_locked: Option<String>,
) -> Div {
    let content = if let Some(image) = player.replay_frame.as_ref() {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                img(ImageSource::Render(Arc::clone(image)))
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
    } else if let Some(error) = player.replay_error.as_ref() {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .p(px(20.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .text_color(rgb(theme::AMBER))
                    .child("Replay unavailable"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child(error.clone()),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("Telemetry playback still follows the lap clock."),
            )
    } else if player.has_replay {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(theme::MUTED))
                    .child("Loading replay"),
            )
    } else if let Some(status) = fetched_locked {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .p(px(20.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .text_color(rgb(theme::TEXT))
                    .child("Replay not downloaded"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child(status),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::MUTED_DIM))
                    .child("Video stays locked until the replay download completes."),
            )
    } else {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .p(px(20.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .text_color(rgb(theme::TEXT))
                    .child("No replay clip attached"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(theme::MUTED))
                    .child("Telemetry playback follows the synthetic lap clock."),
            )
    };
    let mut pane = div()
        .relative()
        .w_full()
        .h(px(230.))
        .flex_none()
        .rounded_lg()
        .bg(rgb(0x020406))
        .border_1()
        .border_color(rgb(theme::BORDER_SOFT))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .child(content);
    if settings.telemetry_hud && !player.samples.is_empty() {
        let cursor = player.telemetry_ms();
        let throttle = pedal_series(&player.samples, player.start_nanos, cursor, false);
        let brake = pedal_series(&player.samples, player.start_nanos, cursor, true);
        pane = pane.child(
            div()
                .absolute()
                .bottom(px(10.))
                .left(px(10.))
                .w(px(220.))
                .p(px(8.))
                .rounded_md()
                .bg(theme::tint(0x05080a, 0xd9))
                .border_1()
                .border_color(rgb(theme::HAIRLINE))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(hud_pedal_preview("THROTTLE", throttle, theme::MINT))
                .child(hud_pedal_preview("BRAKE", brake, theme::RED)),
        );
    }
    pane
}

fn pedal_series(
    samples: &[Sample],
    start_nanos: i64,
    cursor_ms: i32,
    brake: bool,
) -> Vec<(f32, f32)> {
    let from = cursor_ms - 2000;
    let mut series = Vec::new();
    for sample in samples {
        let time_ms = ((sample.time_nanos - start_nanos) / 1_000_000) as i32;
        if time_ms < from || time_ms > cursor_ms {
            continue;
        }
        let x = ((time_ms - from) as f32 / 2000.0).clamp(0.0, 1.0);
        let raw = if brake { sample.brake } else { sample.throttle };
        series.push((x, (raw as f32 / 255.0).clamp(0.0, 1.0)));
    }
    series
}

fn hud_pedal_preview(label: &'static str, series: Vec<(f32, f32)>, color: u32) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED_DIM))
                .child(label),
        )
        .child(
            div()
                .w_full()
                .h(px(22.))
                .rounded_md()
                .bg(rgb(theme::BACKGROUND))
                .child(
                    canvas(
                        move |bounds, _window, _cx| (bounds, series, color),
                        |_bounds, data, window, _cx| {
                            let (bounds, series, color) = data;
                            if series.len() < 2 {
                                return;
                            }
                            let width = bounds.size.width.as_f32().max(1.0);
                            let height = bounds.size.height.as_f32().max(1.0);
                            let mut line = PathBuilder::stroke(px(1.5));
                            for (index, (x, y)) in series.iter().enumerate() {
                                let point = point(
                                    bounds.left() + px(x * width),
                                    bounds.bottom() - px(2.0 + y * (height - 4.0)),
                                );
                                if index == 0 {
                                    line.move_to(point);
                                } else {
                                    line.line_to(point);
                                }
                            }
                            if let Ok(path) = line.build() {
                                window.paint_path(path, rgb(color));
                            }
                        },
                    )
                    .size_full(),
                ),
        )
}

fn steering_wheel(steering: Option<f32>) -> Div {
    div()
        .w(px(46.))
        .h(px(46.))
        .rounded_full()
        .bg(rgb(theme::BACKGROUND))
        .child(
            canvas(
                move |bounds, _window, _cx| (bounds, steering.unwrap_or(0.0)),
                |_bounds, data, window, _cx| {
                    let (bounds, steering) = data;
                    let center_x = bounds.left() + bounds.size.width / 2.0;
                    let center_y = bounds.top() + bounds.size.height / 2.0;
                    let radius = bounds.size.width.min(bounds.size.height).as_f32() / 2.0 - 4.0;
                    let mut circle = PathBuilder::stroke(px(2.));
                    for step in 0..=24 {
                        let angle = std::f32::consts::TAU * step as f32 / 24.0;
                        let point = point(
                            center_x + px(angle.cos() * radius),
                            center_y + px(angle.sin() * radius),
                        );
                        if step == 0 {
                            circle.move_to(point);
                        } else {
                            circle.line_to(point);
                        }
                    }
                    if let Ok(path) = circle.build() {
                        window.paint_path(path, rgb(theme::MUTED_DIM));
                    }
                    let angle = steering.clamp(-1.0, 1.0) * std::f32::consts::PI * 0.75;
                    let mut spoke = PathBuilder::stroke(px(2.5));
                    spoke.move_to(point(center_x, center_y));
                    spoke.line_to(point(
                        center_x + px(angle.sin() * radius),
                        center_y - px(angle.cos() * radius),
                    ));
                    if let Ok(path) = spoke.build() {
                        window.paint_path(path, rgb(theme::MINT));
                    }
                    let mut hub = PathBuilder::fill();
                    hub.move_to(point(center_x - px(2.5), center_y));
                    hub.line_to(point(center_x, center_y - px(2.5)));
                    hub.line_to(point(center_x + px(2.5), center_y));
                    hub.line_to(point(center_x, center_y + px(2.5)));
                    hub.close();
                    if let Ok(path) = hub.build() {
                        window.paint_path(path, rgb(theme::TEXT));
                    }
                },
            )
            .size_full(),
        )
}

fn tyre_heat_color(temp: f32) -> u32 {
    if temp >= 105.0 {
        theme::RED
    } else if temp >= 85.0 {
        theme::AMBER
    } else if temp >= 60.0 {
        theme::CYAN
    } else {
        theme::MUTED_DIM
    }
}

fn map_legend(label: &'static str, color: u32) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(rgb(color)))
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
}

fn map_anchor(follow: bool, cursor_point: Option<(f32, f32)>) -> (f32, f32) {
    if follow {
        cursor_point.unwrap_or((0.5, 0.5))
    } else {
        (0.5, 0.5)
    }
}

#[derive(Clone, Copy)]
struct MapOptions {
    follow: bool,
    centered_follow: bool,
    track_span: f32,
}

struct MapProjection {
    follow: bool,
    anchor: (f32, f32),
    anchor_px: (f32, f32),
    scale: f32,
    cos_r: f32,
    sin_r: f32,
    height: f32,
    pad: f32,
    draw_width: f32,
    draw_height: f32,
}

impl MapProjection {
    fn new(
        width: f32,
        height: f32,
        pad: f32,
        series: &[(f32, f32)],
        cursor: Option<MapCursor>,
        options: MapOptions,
    ) -> Self {
        let draw_width = (width - pad * 2.0).max(1.0);
        let draw_height = (height - pad * 2.0).max(1.0);
        let anchor = map_anchor(options.follow, cursor.map(|cursor| cursor.point));
        if options.follow
            && let Some(cursor) = cursor
        {
            let (min_x, max_x, min_y, max_y) = if series.is_empty() {
                (0.0, 1.0, 0.0, 1.0)
            } else {
                (
                    series.iter().map(|p| p.0).fold(f32::MAX, f32::min),
                    series.iter().map(|p| p.0).fold(f32::MIN, f32::max),
                    series.iter().map(|p| p.1).fold(f32::MAX, f32::min),
                    series.iter().map(|p| p.1).fold(f32::MIN, f32::max),
                )
            };
            let span_x = (max_x - min_x).max(0.001);
            let span_y = (max_y - min_y).max(0.001);
            let fit_scale = (draw_width / span_x).min(draw_height / span_y) * 0.9;
            let distance = cursor.speed_mps.max(0.0) * 2.0 + 10.0;
            let follow_scale =
                (draw_width.min(draw_height) / distance * 0.9) * options.track_span.max(1.0);
            let scale = follow_scale.clamp(fit_scale * 1.5, fit_scale * 6.0) * MAP_FOLLOW_ZOOM;
            let rotation = -cursor.heading - std::f32::consts::FRAC_PI_2;
            let anchor_px = (
                width * 0.5,
                height
                    * if options.centered_follow {
                        0.5
                    } else {
                        MAP_FOLLOW_ANCHOR_Y
                    },
            );
            return Self {
                follow: true,
                anchor,
                anchor_px,
                scale,
                cos_r: rotation.cos(),
                sin_r: rotation.sin(),
                height,
                pad,
                draw_width,
                draw_height,
            };
        }
        Self {
            follow: false,
            anchor,
            anchor_px: (0.0, 0.0),
            scale: 1.0,
            cos_r: 1.0,
            sin_r: 0.0,
            height,
            pad,
            draw_width,
            draw_height,
        }
    }

    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        if self.follow {
            let dx = x - self.anchor.0;
            let depth = -(y - self.anchor.1);
            let rotated_x = dx * self.cos_r - depth * self.sin_r;
            let rotated_y = dx * self.sin_r + depth * self.cos_r;
            (
                self.anchor_px.0 + rotated_x * self.scale,
                self.anchor_px.1 + rotated_y * self.scale * MAP_DEPTH_SCALE,
            )
        } else {
            let tx = 0.5 + (x - self.anchor.0) * self.scale;
            let ty = 0.5 + (y - self.anchor.1) * self.scale;
            (
                self.pad + tx * self.draw_width,
                self.height - self.pad - ty * self.draw_height,
            )
        }
    }
}

fn track_map_view(
    series: Vec<(f32, f32)>,
    colors: Vec<u32>,
    ghost: Vec<(f32, f32)>,
    cursor: Option<MapCursor>,
    second_cursor: Option<(f32, f32)>,
    options: MapOptions,
    ghost_color: u32,
) -> Div {
    div()
        .w_full()
        .h(px(210.))
        .rounded_md()
        .overflow_hidden()
        .bg(rgb(theme::BACKGROUND))
        .border_1()
        .border_color(rgb(theme::BORDER_SOFT))
        .child(
            canvas(
                move |bounds, _window, _cx| {
                    (
                        bounds,
                        series,
                        colors,
                        ghost,
                        cursor,
                        second_cursor,
                        options,
                        ghost_color,
                    )
                },
                |_bounds, data, window, _cx| {
                    let (
                        bounds,
                        series,
                        colors,
                        ghost,
                        cursor,
                        second_cursor,
                        options,
                        ghost_color,
                    ) = data;
                    let width = bounds.size.width.as_f32();
                    let height = bounds.size.height.as_f32();
                    let pad = 14.0f32;
                    let projection =
                        MapProjection::new(width, height, pad, &series, cursor, options);
                    let map_point = |x: f32, y: f32| {
                        let (local_x, local_y) = projection.point(x, y);
                        point(bounds.left() + px(local_x), bounds.top() + px(local_y))
                    };
                    if ghost.len() >= 2 {
                        let mut dashes = PathBuilder::stroke(px(1.5));
                        for (index, pair) in ghost.windows(2).enumerate() {
                            if !index.is_multiple_of(2) {
                                continue;
                            }
                            dashes.move_to(map_point(pair[0].0, pair[0].1));
                            dashes.line_to(map_point(pair[1].0, pair[1].1));
                        }
                        if let Ok(path) = dashes.build() {
                            window.paint_path(path, theme::tint(ghost_color, 0x99));
                        }
                    }
                    if series.len() >= 2 {
                        let mut base = PathBuilder::stroke(px(4.));
                        for (index, (x, y)) in series.iter().enumerate() {
                            let point = map_point(*x, *y);
                            if index == 0 {
                                base.move_to(point);
                            } else {
                                base.line_to(point);
                            }
                        }
                        if let Ok(path) = base.build() {
                            window.paint_path(path, rgb(theme::PANEL_RAISED));
                        }
                        let mut throttle = PathBuilder::stroke(px(2.2));
                        let mut brake = PathBuilder::stroke(px(2.2));
                        for index in 0..series.len() - 1 {
                            let color = colors.get(index).copied().unwrap_or(theme::MUTED_DIM);
                            if color != theme::MINT && color != theme::RED {
                                continue;
                            }
                            let from = map_point(series[index].0, series[index].1);
                            let to = map_point(series[index + 1].0, series[index + 1].1);
                            let builder = if color == theme::MINT {
                                &mut throttle
                            } else {
                                &mut brake
                            };
                            builder.move_to(from);
                            builder.line_to(to);
                        }
                        if let Ok(path) = throttle.build() {
                            window.paint_path(path, rgb(theme::MINT));
                        }
                        if let Ok(path) = brake.build() {
                            window.paint_path(path, rgb(theme::RED));
                        }
                    }
                    if let Some(cursor) = cursor {
                        let center = map_point(cursor.point.0, cursor.point.1);
                        let cx = center.x;
                        let cy = center.y;
                        let mut dot = PathBuilder::fill();
                        for step in 0..=12 {
                            let angle = std::f32::consts::TAU * step as f32 / 12.0;
                            let point =
                                point(cx + px(angle.cos() * 6.0), cy + px(angle.sin() * 6.0));
                            if step == 0 {
                                dot.move_to(point);
                            } else {
                                dot.line_to(point);
                            }
                        }
                        dot.close();
                        if let Ok(path) = dot.build() {
                            window.paint_path(path, rgb(theme::TEXT));
                        }
                    }
                    if let Some((x, y)) = second_cursor {
                        let center = map_point(x, y);
                        let cx = center.x;
                        let cy = center.y;
                        let mut dot = PathBuilder::fill();
                        for step in 0..=12 {
                            let angle = std::f32::consts::TAU * step as f32 / 12.0;
                            let point =
                                point(cx + px(angle.cos() * 5.0), cy + px(angle.sin() * 5.0));
                            if step == 0 {
                                dot.move_to(point);
                            } else {
                                dot.line_to(point);
                            }
                        }
                        dot.close();
                        if let Ok(path) = dot.build() {
                            window.paint_path(path, rgb(theme::AMBER));
                        }
                    }
                },
            )
            .size_full(),
        )
}

fn empty_chart(message: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(120.))
        .rounded_md()
        .bg(rgb(theme::BACKGROUND))
        .border_1()
        .border_color(rgb(theme::BORDER_SOFT))
        .text_size(px(12.))
        .text_color(rgb(theme::MUTED))
        .child(message)
}

fn legend_dot(label: &'static str, color: u32) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(rgb(color)))
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
}

fn legend_line(label: &'static str, color: u32) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .child(div().w(px(16.)).h(px(2.)).bg(rgb(color)))
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme::MONO)
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
}

fn overlay_shell(id: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(12.))
        .w(px(580.))
        .max_h(relative(0.9))
        .overflow_y_scroll()
        .p(px(20.))
        .rounded_lg()
        .bg(rgb(theme::PANEL))
        .border_1()
        .border_color(rgb(theme::HAIRLINE))
}

fn overlay_frame(panel: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .items_center()
        .bg(theme::tint(0x05080a, 0xaa))
        .occlude()
        .child(panel)
}

fn shortcut_row(keys: impl Into<SharedString>, description: &'static str) -> Div {
    div()
        .flex()
        .justify_between()
        .gap(px(16.))
        .py(px(3.))
        .child(
            div()
                .w(px(230.))
                .font_family(theme::MONO)
                .text_size(px(12.))
                .text_color(rgb(theme::MINT))
                .child(keys.into()),
        )
        .child(
            div()
                .flex_1()
                .text_size(px(12.))
                .text_color(rgb(theme::MUTED))
                .child(description),
        )
}

fn track_key_of(record: &LapRecord) -> String {
    if record.track_id.trim().is_empty() {
        record.track_label.trim().to_lowercase()
    } else {
        record.track_id.clone()
    }
}

fn load_binding(
    cx: &App,
    keystroke: &str,
    action: Box<dyn Action>,
    context: Option<&str>,
) -> KeyBinding {
    let predicate = context.map(|context| {
        Rc::new(KeyBindingContextPredicate::parse(context).expect("valid key context"))
    });
    let keystroke = platform_keystroke(keystroke);
    KeyBinding::load(&keystroke, action, predicate, false, None, cx).expect("valid key binding")
}

pub(crate) fn bind_keys(cx: &mut App) {
    let bindings = [
        load_binding(cx, "secondary-1", Box::new(SelectLibrary), Some("Shell")),
        load_binding(cx, "secondary-2", Box::new(SelectCommunity), Some("Shell")),
        load_binding(cx, "secondary-3", Box::new(SelectRecord), Some("Shell")),
        load_binding(cx, "secondary-4", Box::new(SelectSettings), Some("Shell")),
        load_binding(
            cx,
            "y",
            Box::new(ToggleCommunityTab),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "secondary-shift-f",
            Box::new(CycleCommunityKind),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "secondary-shift-k",
            Box::new(CycleCommunitySort),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "secondary-shift-i",
            Box::new(CommunitySignIn),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-o",
            Box::new(CommunitySignOut),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-r",
            Box::new(RetryCommunity),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-m",
            Box::new(LoadMoreCommunity),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-p",
            Box::new(PublishSelected),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-u",
            Box::new(UploadReplaySelected),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-l",
            Box::new(UnpublishSelected),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-w",
            Box::new(DownloadReplaySelected),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-j",
            Box::new(RemoveFetchedSelected),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-y",
            Box::new(ToggleSettingsSync),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "secondary-shift-g",
            Box::new(ToggleAnalyticsConsent),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "secondary-shift-h",
            Box::new(ToggleAutoPublish),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "secondary-shift-z",
            Box::new(CancelUpload),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-q",
            Box::new(CancelDownload),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-2",
            Box::new(ResendCommunityCode),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-n",
            Box::new(SyncSettingsNow),
            Some("Shell"),
        ),
        load_binding(cx, "secondary-k", Box::new(OpenPalette), Some("Shell")),
        load_binding(cx, "f1", Box::new(OpenHelp), Some("Shell && !TextInput")),
        load_binding(cx, "?", Box::new(OpenHelp), Some("Shell && !TextInput")),
        load_binding(cx, "escape", Box::new(CloseTop), Some("Shell")),
        load_binding(cx, "tab", Box::new(FocusNext), Some("Shell")),
        load_binding(cx, "shift-tab", Box::new(FocusPrev), Some("Shell")),
        load_binding(cx, "enter", Box::new(Primary), Some("Shell && !TextInput")),
        load_binding(cx, "enter", Box::new(TextPrimary), Some("TextInput")),
        load_binding(cx, "up", Box::new(TextNavigatePrev), Some("TextInput")),
        load_binding(cx, "down", Box::new(TextNavigateNext), Some("TextInput")),
        load_binding(cx, "up", Box::new(LibraryUp), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "down",
            Box::new(LibraryDown),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "s", Box::new(CycleSort), Some("Shell && !TextInput")),
        load_binding(cx, "/", Box::new(FocusSearch), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "secondary-f",
            Box::new(FocusSearch),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "i", Box::new(ImportBackup), Some("Shell && !TextInput")),
        load_binding(cx, "secondary-i", Box::new(ImportBackup), Some("Shell")),
        load_binding(
            cx,
            "delete",
            Box::new(RequestDelete),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "secondary-backspace",
            Box::new(RequestDelete),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "b",
            Box::new(BackToLibrary),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "space",
            Box::new(TogglePlay),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "left", Box::new(StepBack), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "right",
            Box::new(StepForward),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-left",
            Box::new(BigStepBack),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-right",
            Box::new(BigStepForward),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "home", Box::new(SeekStart), Some("Shell && !TextInput")),
        load_binding(cx, "end", Box::new(SeekEnd), Some("Shell && !TextInput")),
        load_binding(cx, "v", Box::new(CycleSpeed), Some("Shell && !TextInput")),
        load_binding(cx, "o", Box::new(ToggleLoop), Some("Shell && !TextInput")),
        load_binding(cx, "n", Box::new(NextBrake), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "shift-n",
            Box::new(PreviousBrake),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "h", Box::new(ToggleHeader), Some("Shell && !TextInput")),
        load_binding(cx, "g", Box::new(ToggleGhost), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "z",
            Box::new(CycleRulerZoom),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "x", Box::new(ResetMapView), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "k",
            Box::new(CompareLibrary),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "e", Box::new(EditLap), Some("Shell && !TextInput")),
        load_binding(cx, "secondary-e", Box::new(ExportLibrary), Some("Shell")),
        load_binding(cx, "secondary-shift-x", Box::new(ExportCsv), Some("Shell")),
        load_binding(
            cx,
            "secondary-shift-t",
            Box::new(CycleEditTyre),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-c",
            Box::new(CycleEditTcs),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-b",
            Box::new(CycleEditBrake),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-e",
            Box::new(CycleEditEventKind),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-v",
            Box::new(CycleEditEventSuggestion),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "secondary-shift-d",
            Box::new(CycleEditDriverSuggestion),
            Some("Shell"),
        ),
        load_binding(cx, "secondary-shift-s", Box::new(SaveEdit), Some("Shell")),
        load_binding(cx, "secondary-a", Box::new(SelectAllLaps), Some("Shell")),
        load_binding(
            cx,
            "secondary-shift-a",
            Box::new(ClearExportSelection),
            Some("Shell"),
        ),
        load_binding(
            cx,
            "c",
            Box::new(RecordConnect),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "l",
            Box::new(RecordCapture),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "r", Box::new(ReplayImport), Some("Shell && !TextInput")),
        load_binding(cx, "t", Box::new(ReplayRetry), Some("Shell && !TextInput")),
        load_binding(cx, "m", Box::new(ReplayManual), Some("Shell && !TextInput")),
        load_binding(cx, "f", Box::new(ReplayReview), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "a",
            Box::new(ReplayAdvanced),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "p",
            Box::new(ReplayPresetNext),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "1",
            Box::new(ReplayResolutionNext),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "2",
            Box::new(ReplayCodecNext),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "3",
            Box::new(ReplayKeyframesNext),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "4",
            Box::new(ReplayAudioNext),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "d",
            Box::new(ReplayDiscard),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "secondary-s", Box::new(ReplaySave), Some("Shell")),
        load_binding(cx, "secondary-n", Box::new(FocusWindow), Some("Shell")),
        load_binding(cx, "secondary-q", Box::new(Quit), Some("Shell")),
        load_binding(cx, "u", Box::new(ToggleUnits), Some("Shell && !TextInput")),
        load_binding(
            cx,
            "shift-h",
            Box::new(ToggleHud),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-e",
            Box::new(ToggleEventTags),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-r",
            Box::new(RefreshEvents),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-p",
            Box::new(SaveOwnerPsn),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-o",
            Box::new(ClearOwnerProfile),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-f",
            Box::new(RefreshOwnerProfile),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-k",
            Box::new(SaveGridStatsKey),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-c",
            Box::new(ClearGridStatsKey),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-u",
            Box::new(RefreshStaleProfiles),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-s",
            Box::new(SelectNextSavedProfile),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-z",
            Box::new(SelectPreviousSavedProfile),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-y",
            Box::new(RefreshSelectedSavedProfile),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-m",
            Box::new(RemoveSelectedSavedProfile),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-v",
            Box::new(CycleDefaultSpeed),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-w",
            Box::new(CycleChartWindow),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-a",
            Box::new(ToggleOpenEditAfterCapture),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-g",
            Box::new(CycleLibraryGrouping),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-d",
            Box::new(CopyDiagnostics),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-i",
            Box::new(ImportArchivesFromSettings),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-x",
            Box::new(ExportArchiveFromSettings),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-j",
            Box::new(ToggleAnalyticsInternal),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-l",
            Box::new(OpenGridStats),
            Some("Shell && !TextInput"),
        ),
        load_binding(
            cx,
            "shift-t",
            Box::new(OpenGranTurismo),
            Some("Shell && !TextInput"),
        ),
        load_binding(cx, "backspace", Box::new(Backspace), Some("TextInput")),
        load_binding(cx, "delete", Box::new(Delete), Some("TextInput")),
        load_binding(cx, "left", Box::new(Left), Some("TextInput")),
        load_binding(cx, "right", Box::new(Right), Some("TextInput")),
        load_binding(cx, "shift-left", Box::new(SelectLeft), Some("TextInput")),
        load_binding(cx, "shift-right", Box::new(SelectRight), Some("TextInput")),
        load_binding(cx, "secondary-a", Box::new(SelectAll), Some("TextInput")),
        load_binding(cx, "home", Box::new(Home), Some("TextInput")),
        load_binding(cx, "end", Box::new(End), Some("TextInput")),
        load_binding(cx, "secondary-v", Box::new(Paste), Some("TextInput")),
        load_binding(cx, "secondary-c", Box::new(Copy), Some("TextInput")),
        load_binding(cx, "secondary-x", Box::new(Cut), Some("TextInput")),
    ];
    cx.bind_keys(bindings);
}

fn register_system_menu(cx: &mut App, services: &Arc<AppServices>) {
    let sender = services.commands.clone();
    cx.on_action(move |_: &Quit, _cx| {
        let _ = sender.send(ShellCommand::QuitRequested);
    });
    cx.set_menus([Menu::new("LapCraft").items([MenuItem::action("Quit LapCraft", Quit)])]);
}

fn queue_initial_open_paths(commands: &Sender<ShellCommand>, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let _ = commands.send(ShellCommand::OpenFiles(paths));
}

pub fn run_app(secrets: Arc<dyn SecretStore>, launch_args: Vec<PathBuf>) -> gpui::Result<()> {
    let build = BuildInfo::current();
    let paths = default_paths(build.channel);
    let lock = match SingleInstance::acquire(&paths.cache_dir, build.app_id) {
        Ok(lock) => lock,
        Err(InstanceError::AlreadyRunning) => {
            if let Err(error) = InstanceBridge::send_retrying(
                instance_bridge_path(&paths),
                &launch_command(launch_args.clone()),
                INSTANCE_SEND_RETRY_TIMEOUT,
                INSTANCE_SEND_RETRY_INTERVAL,
            ) {
                return Err(std::io::Error::other(format!(
                    "could not forward to the running LapCraft instance: {error}"
                ))
                .into());
            }
            return Ok(());
        }
        Err(InstanceError::Io(error)) => {
            return Err(std::io::Error::other(format!(
                "could not acquire the LapCraft instance lock: {error}"
            ))
            .into());
        }
    };
    if let Err(error) =
        recover_update_on_startup(&paths, lapcraft_platform::InstallPlan::for_current_app)
    {
        eprintln!("lapcraft: could not recover interrupted update: {error}");
    }
    let bridge = match InstanceBridge::bind(instance_bridge_path(&paths)) {
        Ok(bridge) => Some(bridge),
        Err(error) => {
            eprintln!("lapcraft: could not bind the instance bridge: {error}");
            None
        }
    };
    let queued_open_paths = Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
    let queued_open_urls = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let open_url_commands = Arc::new(std::sync::Mutex::new(None::<Sender<ShellCommand>>));
    let callback_paths = queued_open_paths.clone();
    let callback_urls = queued_open_urls.clone();
    let callback_commands = open_url_commands.clone();
    let application = gpui_platform::application().with_quit_mode(QuitMode::Default);
    application.on_open_urls(move |urls| {
        let paths: Vec<PathBuf> = classify_urls(&urls)
            .into_iter()
            .map(FileRoute::into_path)
            .collect();
        let other_urls: Vec<String> = urls
            .into_iter()
            .filter(|url| !url.trim().to_ascii_lowercase().starts_with("file://"))
            .collect();
        if paths.is_empty() && other_urls.is_empty() {
            return;
        }
        let sender = callback_commands
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(sender) = sender {
            if !paths.is_empty() {
                let _ = sender.send(ShellCommand::OpenFiles(paths));
            }
            for url in other_urls {
                let _ = sender.send(ShellCommand::OpenUrl(url));
            }
        } else {
            callback_paths
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .extend(paths);
            callback_urls
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .extend(other_urls);
        }
    });
    application.run(move |cx: &mut App| {
        let services = Arc::new(AppServices::system(paths, secrets));
        *open_url_commands
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(services.commands.clone());
        let queued_paths = std::mem::take(
            &mut *queued_open_paths
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        queue_initial_open_paths(&services.commands, queued_paths);
        let queued_urls = std::mem::take(
            &mut *queued_open_urls
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for url in queued_urls {
            let _ = services.commands.send(ShellCommand::OpenUrl(url));
        }
        queue_initial_open_paths(&services.commands, launch_args);
        let fonts: Vec<Cow<'static, [u8]>> = vec![
            Cow::Borrowed(include_bytes!("../assets/fonts/geist_regular.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/geist_medium.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/geist_semibold.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/geist_bold.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/geist_black.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/geist_mono_regular.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/geist_mono_semibold.ttf")),
        ];
        if let Err(error) = cx.text_system().add_fonts(fonts) {
            eprintln!("font load failed: {error}");
        }
        bind_keys(cx);
        register_app_quit(cx, &services);
        register_system_menu(cx, &services);
        let shell = Shell::new(
            services.clone(),
            bridge.map(|bridge| Box::new(bridge) as Box<dyn InstanceSource>),
            ShellOs::current(),
            Some(lock),
        );
        shell.open_window(cx);
        shell.spawn_command_loop(cx).detach();
        cx.activate(true);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
    use lapcraft_app::{HttpRequest, HttpResponse, HttpTransport};
    use lapcraft_domain::Sample;
    use lapcraft_formats::{
        LapRecord, ReplayAudio, ReplayCodec, ReplayKeyframes, ReplayPreset, ReplayResolution,
    };
    use lapcraft_platform::{InstallError, UpdateRequest, UpdateResponse, UpdateTransport};
    use lapcraft_storage::LapStore;
    use std::collections::VecDeque;
    use std::fs;
    use std::io::{self, Read};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn simulate_keys(cx: &mut VisualTestContext, keys: &str) {
        cx.simulate_keystrokes(&platform_keystroke(keys));
    }

    fn temp_paths(name: &str) -> AppPaths {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("lapcraft-ui-{name}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        let paths = AppPaths {
            data_dir: root.join("data"),
            config_dir: root.join("config"),
            cache_dir: root.join("cache"),
        };
        Settings {
            onboarding_complete: true,
            seed_version: SEED_LAPS_VERSION,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        paths
    }

    fn with_app(paths: AppPaths, test: impl FnOnce(Entity<AppState>, &mut VisualTestContext)) {
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| AppState::new(paths, window, cx));
        test(entity, cx);
    }

    fn with_app_runtime(
        paths: AppPaths,
        runtime: Arc<CaptureRuntime>,
        test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
    ) {
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            runtime,
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_services_and_transport(
                services,
                Arc::new(UreqTransport::new()),
                None,
                window,
                cx,
            )
        });
        test(entity, cx);
    }

    fn with_app_services(
        paths: AppPaths,
        secrets: Arc<dyn SecretStore>,
        test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
    ) {
        with_app_services_country(paths, secrets, None, test);
    }

    fn with_app_services_country(
        paths: AppPaths,
        secrets: Arc<dyn SecretStore>,
        device_country_code: Option<&str>,
        test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
    ) {
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_services_and_country(
                paths,
                secrets,
                Arc::new(UreqTransport::new()),
                device_country_code.map(str::to_owned),
                window,
                cx,
            )
        });
        test(entity, cx);
    }

    fn with_app_transport(
        paths: AppPaths,
        transport: Arc<dyn HttpTransport>,
        test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
    ) {
        with_app_transport_country(paths, transport, None, test);
    }

    fn with_app_transport_country(
        paths: AppPaths,
        transport: Arc<dyn HttpTransport>,
        device_country_code: Option<&str>,
        test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
    ) {
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_services_and_country(
                paths,
                Arc::new(MemorySecretStore::new()),
                transport,
                device_country_code.map(str::to_owned),
                window,
                cx,
            )
        });
        test(entity, cx);
    }

    fn with_app_platform(
        paths: AppPaths,
        activation: Arc<dyn lapcraft_platform::ActivationPolicy>,
        hide_from_dock_supported: bool,
        test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
    ) {
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_platform(
                paths,
                Arc::new(MemorySecretStore::new()),
                Arc::new(UreqTransport::new()),
                None,
                ActivationConfig {
                    policy: activation,
                    hide_from_dock_supported,
                },
                window,
                cx,
            )
        });
        test(entity, cx);
    }

    fn drive_app(entity: &Entity<AppState>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.drive_tasks(window, cx));
        });
    }

    struct RecordingActivationPolicy {
        calls: Mutex<Vec<bool>>,
    }

    impl RecordingActivationPolicy {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<bool> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl lapcraft_platform::ActivationPolicy for RecordingActivationPolicy {
        fn set(&self, hide_from_dock: bool) {
            self.calls.lock().unwrap().push(hide_from_dock);
        }
    }

    struct FakeTransport {
        requests: Mutex<Vec<HttpRequest>>,
        responses: Mutex<VecDeque<Result<HttpResponse, String>>>,
    }

    impl FakeTransport {
        fn new(responses: impl IntoIterator<Item = Result<HttpResponse, String>>) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                responses: Mutex::new(responses.into_iter().collect()),
            })
        }

        fn requests(&self) -> Vec<HttpRequest> {
            self.requests.lock().unwrap().clone()
        }

        fn urls(&self) -> Vec<String> {
            self.requests()
                .into_iter()
                .map(|request| request.url)
                .collect()
        }
    }

    impl HttpTransport for FakeTransport {
        fn get(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
            self.requests.lock().unwrap().push(request.clone());
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err("unexpected request".to_owned()))
        }
    }

    struct BlockingTransport {
        inner: Arc<FakeTransport>,
        started: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        gate: Arc<(Mutex<bool>, std::sync::Condvar)>,
        block_first: std::sync::atomic::AtomicBool,
    }

    impl BlockingTransport {
        fn new(
            inner: Arc<FakeTransport>,
            started: std::sync::mpsc::Sender<()>,
            gate: Arc<(Mutex<bool>, std::sync::Condvar)>,
        ) -> Self {
            Self {
                inner,
                started: Mutex::new(Some(started)),
                gate,
                block_first: std::sync::atomic::AtomicBool::new(true),
            }
        }

        fn urls(&self) -> Vec<String> {
            self.inner.urls()
        }
    }

    impl HttpTransport for BlockingTransport {
        fn get(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
            if self
                .block_first
                .swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                if let Some(sender) = self.started.lock().unwrap().take() {
                    let _ = sender.send(());
                }
                let (lock, condvar) = &*self.gate;
                let mut released = lock.lock().unwrap();
                while !*released {
                    released = condvar.wait(released).unwrap();
                }
            }
            self.inner.get(request)
        }
    }

    fn fake_ok(body: &str) -> Result<HttpResponse, String> {
        Ok(HttpResponse {
            status: 200,
            body: body.to_owned(),
        })
    }

    fn set_lap_driver(paths: &AppPaths, lap_id: &str, psn: &str) {
        let store = LapStore::new(&paths.data_dir);
        let mut record = store.load(lap_id).unwrap();
        record.driver_psn_id = Some(psn.to_owned());
        store.save(lap_id, &record).unwrap();
    }

    fn save_profile_book(paths: &AppPaths, book: &ProfileBook) {
        DriverProfileStore::new(&paths.config_dir)
            .save_book(book)
            .unwrap();
    }

    fn save_lap(
        paths: &AppPaths,
        id: &str,
        captured_at: &str,
        lap_ms: i32,
        track: &str,
        samples: Vec<Sample>,
    ) {
        let store = LapStore::new(&paths.data_dir);
        let mut record = LapRecord::new(captured_at, lap_ms);
        record.track_label = track.to_owned();
        record.car_code = 3474;
        record.car_name = "Test Car".to_owned();
        record.start_tick_nanos = samples.first().map_or(0, |sample| sample.time_nanos);
        record.end_tick_nanos = samples
            .last()
            .map_or(lap_ms as i64 * 1_000_000, |sample| sample.time_nanos);
        store.save(id, &record).unwrap();
        store.write_samples(id, &samples).unwrap();
    }

    fn sample_at(ms: i64, speed: f32) -> Sample {
        let mut sample = Sample::test_sample(ms * 1_000_000, 1, 0);
        sample.speed_mps = speed;
        sample.throttle = 200;
        sample
    }

    fn iso_at(ms: i64) -> String {
        time::OffsetDateTime::from_unix_timestamp(ms / 1_000)
            .unwrap()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    }

    fn save_lap_event(paths: &AppPaths, lap_id: &str, event: Option<EventTag>) {
        let store = LapStore::new(&paths.data_dir);
        let mut record = store.load(lap_id).unwrap();
        record.event = event;
        store.save(lap_id, &record).unwrap();
    }

    fn cached_event(
        id: &str,
        kind: EventKind,
        label: &str,
        start_ms: i64,
        end_ms: i64,
        track_name: Option<&str>,
    ) -> CachedEvent {
        CachedEvent {
            id: id.to_owned(),
            kind,
            label: label.to_owned(),
            series: None,
            round: None,
            car_class: None,
            track_name: track_name.map(str::to_owned),
            owner_car_name: None,
            start_ms,
            end_ms,
            source: "gridstats".to_owned(),
            fetched_at_ms: 0,
            laps: None,
            tyre_family: None,
            tyre_compounds: Vec::new(),
            cars: Vec::new(),
        }
    }

    fn save_event_cache(paths: &AppPaths, events: Vec<CachedEvent>) {
        let now = current_time_ms();
        EventCacheStore::new(&paths.cache_dir)
            .save(&EventCacheFile {
                gridstats_fetched_at_ms: now,
                polyphony_fetched_at_ms: now,
                polyphony_folder: 2,
                events,
            })
            .unwrap();
    }

    fn profile(psn: &str, nickname: &str) -> DriverProfile {
        DriverProfile {
            psn_id: psn.to_owned(),
            nickname: nickname.to_owned(),
            country_code: Some("JP".to_owned()),
            dr: Some("B".to_owned()),
            sr: Some("S".to_owned()),
            fetched_at_ms: Some(current_time_ms()),
            not_found: false,
        }
    }

    fn event_tag(
        id: &str,
        kind: EventKind,
        label: &str,
        start_ms: Option<i64>,
        end_ms: Option<i64>,
    ) -> EventTag {
        EventTag {
            id: id.to_owned(),
            kind,
            label: label.to_owned(),
            series: None,
            round: None,
            car_class: None,
            auto: false,
            start_ms,
            end_ms,
        }
    }

    #[test]
    fn palette_filter_matches_labels_case_insensitively() {
        assert_eq!(filter_palette("").len(), PaletteCommand::ALL.len());
        assert_eq!(filter_palette("go to lib"), vec![PaletteCommand::GoLibrary]);
        assert_eq!(
            filter_palette("capture"),
            vec![PaletteCommand::CaptureLap, PaletteCommand::CancelCapture]
        );
        assert!(filter_palette("no such command").is_empty());
    }

    #[test]
    fn platform_modifiers_and_bindings_follow_desktop_os() {
        assert_eq!(secondary_modifier_for(DesktopOs::Macos), "⌘");
        assert_eq!(secondary_modifier_for(DesktopOs::Linux), "Super+");
        assert_eq!(secondary_modifier_for(DesktopOs::Windows), "Ctrl+");
        assert_eq!(
            platform_keystroke_for("secondary-shift-k", DesktopOs::Linux),
            "super-shift-k"
        );
        assert_eq!(
            platform_keystroke_for("secondary-shift-k", DesktopOs::Macos),
            "secondary-shift-k"
        );
        assert_eq!(
            platform_keystroke_for("secondary-shift-k", DesktopOs::Windows),
            "secondary-shift-k"
        );
        assert_eq!(
            platform_keystroke_for("secondary-k secondary-1", DesktopOs::Linux),
            "super-k super-1"
        );
    }

    #[test]
    fn seed_laps_import_once_and_stamp_capture_times() {
        let paths = temp_paths("seed-direct");
        let store = LapStore::new(&paths.data_dir);
        assert!(seed_laps(&store));
        let ids = store.list_ids();
        assert_eq!(ids.len(), 2);
        let old = parse_rfc3339_ms("2026-11-02T00:00:00Z").unwrap();
        for id in &ids {
            let record = store.load(id).unwrap();
            assert!(parse_rfc3339_ms(&record.captured_at).unwrap() > old);
        }
        assert!(!seed_laps(&store));
        assert_eq!(store.list_ids().len(), 2);
    }

    #[test]
    fn fresh_install_seeds_laps_and_opens_onboarding() {
        let paths = temp_paths("onboarding-fresh");
        Settings::default()
            .save(&paths.config_dir.join("settings.json"))
            .unwrap();
        with_app(paths.clone(), |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::Onboarding));
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Welcome));
                assert_eq!(app.library.len(), 2);
                assert!(!app.settings.onboarding_complete);
                assert_eq!(app.settings.seed_version, SEED_LAPS_VERSION);
                assert!(!app.settings.analytics_enabled);
                assert!(app.settings.ps5_ip.is_empty());
            });
        });
        let saved = Settings::load(&paths.config_dir.join("settings.json"));
        assert_eq!(saved.seed_version, SEED_LAPS_VERSION);
        assert!(!saved.onboarding_complete);
    }

    #[test]
    fn existing_install_skips_onboarding_and_seed_laps() {
        let paths = temp_paths("onboarding-existing");
        let settings_path = paths.config_dir.join("settings.json");
        Settings {
            first_run_complete: true,
            onboarding_complete: false,
            seed_version: 0,
            ..Settings::default()
        }
        .save(&settings_path)
        .unwrap();
        with_app(paths.clone(), |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.onboarding_step, None);
                assert!(app.library.is_empty());
                assert!(app.settings.onboarding_complete);
                assert_eq!(app.settings.seed_version, SEED_LAPS_VERSION);
            });
        });
        let saved = Settings::load(&settings_path);
        assert!(saved.onboarding_complete);
        assert_eq!(saved.seed_version, SEED_LAPS_VERSION);
        assert_eq!(LapStore::new(&paths.data_dir).list_ids().len(), 0);
    }

    #[test]
    fn onboarding_tour_walks_through_laps_compare_and_palette() {
        let paths = temp_paths("onboarding-tour");
        let settings_path = paths.config_dir.join("settings.json");
        Settings::default().save(&settings_path).unwrap();
        with_app(paths, |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::Onboarding));
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Welcome));
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::OpenLap));
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Player));
                assert!(app.player.is_some());
                assert_eq!(app.overlay, Some(Overlay::Onboarding));
            });
            cx.update(|_window, cx| {
                entity.update(cx, |app, cx| app.start_compare_from_player(cx));
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::ComparePick));
                assert!(app.compare_mode);
                assert_eq!(app.overlay, Some(Overlay::Onboarding));
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Compare));
                assert!(app.compare.is_some());
                assert_eq!(app.overlay, Some(Overlay::Onboarding));
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Record));
                assert_eq!(app.section, Section::Record);
            });
            simulate_keys(cx, "left");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Compare));
                assert!(app.compare.is_some());
            });
            simulate_keys(cx, "right");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Record));
                assert_eq!(app.section, Section::Record);
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Community));
                assert_eq!(app.section, Section::Community);
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Settings));
                assert_eq!(app.section, Section::Settings);
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::CommandPalette));
                assert_eq!(app.section, Section::Library);
            });
            simulate_keys(cx, "secondary-k");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::Palette));
                assert_eq!(app.onboarding_step, None);
                assert!(app.settings.onboarding_complete);
                assert!(app.settings.first_run_complete);
            });
        });
        assert!(Settings::load(&settings_path).onboarding_complete);
    }

    #[test]
    fn onboarding_open_lap_can_use_command_palette_and_escape_skips() {
        let paths = temp_paths("onboarding-palette-open");
        Settings::default()
            .save(&paths.config_dir.join("settings.json"))
            .unwrap();
        with_app(paths.clone(), |entity, cx| {
            simulate_keys(cx, "enter");
            simulate_keys(cx, "secondary-k");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::Palette));
                assert_eq!(app.onboarding_step, Some(OnboardingStep::OpenLap));
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("open selected lap", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Player));
                assert_eq!(app.overlay, Some(Overlay::Onboarding));
                assert!(app.player.is_some());
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.onboarding_step, None);
                assert!(app.settings.onboarding_complete);
                assert_eq!(app.section, Section::Library);
            });
        });
    }

    #[test]
    fn palette_command_replays_welcome_tour() {
        let paths = temp_paths("onboarding-replay");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("show welcome tour", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::Onboarding));
                assert_eq!(app.onboarding_step, Some(OnboardingStep::Welcome));
                assert!(app.settings.onboarding_complete);
            });
        });
    }

    #[test]
    fn palette_covers_each_command_once_with_unique_labels() {
        let mut labels = HashSet::new();
        assert_eq!(PaletteCommand::ALL.len(), 107);
        for command in PaletteCommand::ALL {
            let label = command.label();
            assert!(!label.trim().is_empty());
            assert!(labels.insert(label), "duplicate palette label: {label}");
            assert!(
                filter_palette(&label.to_lowercase()).contains(&command),
                "palette query did not find: {label}"
            );
        }
    }

    #[test]
    fn first_run_intro_actions_persist_without_enabling_analytics_or_capture() {
        let paths = temp_paths("first-run-record");
        let settings_path = paths.config_dir.join("settings.json");
        with_app(paths.clone(), |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert!(app.first_run_active());
                assert!(!app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
                assert!(app.overlay.is_none());
                assert!(!app.capture.is_running());
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_first_run_record(window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Record);
                assert!(app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
                assert!(!app.capture.is_running());
            });
            assert!(Settings::load(&settings_path).first_run_complete);
        });

        let paths = temp_paths("first-run-import");
        let settings_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_first_run_import(window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert!(app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
            });
            assert!(Settings::load(&settings_path).first_run_complete);
        });
    }

    #[test]
    fn first_run_shortcuts_c_and_i_complete_intro_from_library() {
        let paths = temp_paths("first-run-c-shortcut");
        let settings_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "c");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Record);
                assert!(app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
                assert!(app.overlay.is_none());
                assert!(!app.capture.is_running());
            });
            assert!(Settings::load(&settings_path).first_run_complete);
        });

        let paths = temp_paths("first-run-i-shortcut");
        let settings_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "i");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Library);
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert!(app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
            });
            assert!(Settings::load(&settings_path).first_run_complete);
        });
    }

    #[test]
    fn first_run_palette_and_sidebar_routes_complete_intro() {
        let paths = temp_paths("first-run-palette-record");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field
                        .update(cx, |field, cx| field.set_text("go to record", window, cx));
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Record);
                assert!(app.settings.first_run_complete);
                assert!(app.overlay.is_none());
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
            });
        });

        let paths = temp_paths("first-run-palette-import");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("import library backup", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert!(app.settings.first_run_complete);
            });
        });

        let paths = temp_paths("first-run-sidebar-record");
        let settings_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_section(Section::Record, window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Record);
                assert!(app.settings.first_run_complete);
                assert!(app.overlay.is_none());
                assert!(!app.settings.analytics_enabled);
                assert_eq!(app.settings.ps5_ip, "");
            });
            assert!(Settings::load(&settings_path).first_run_complete);
        });

        let paths = temp_paths("first-run-sidebar-settings");
        with_app(paths, |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_section(Section::Settings, window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Settings);
                assert!(app.settings.first_run_complete);
                assert!(!app.settings.analytics_enabled);
            });
        });
    }

    #[test]
    fn first_run_enter_opens_record_and_library_with_laps_skips_intro() {
        let paths = temp_paths("first-run-enter");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Record);
                assert!(app.settings.first_run_complete);
            });
        });

        let paths = temp_paths("first-run-existing-laps");
        save_lap(
            &paths,
            "lap-existing",
            "2026-11-22T10:00:00Z",
            90_000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0)],
        );
        with_app(paths, |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert!(!app.first_run_active());
                assert!(app.settings.first_run_complete);
            });
        });
    }

    #[test]
    fn library_loads_sorts_and_opens_a_lap() {
        let paths = temp_paths("library");
        save_lap(
            &paths,
            "lap-older",
            "2026-11-21T10:00:00Z",
            91_000,
            "Suzuka Circuit",
            vec![
                sample_at(0, 10.0),
                sample_at(500, 20.0),
                sample_at(1000, 30.0),
            ],
        );
        save_lap(
            &paths,
            "lap-newer",
            "2026-11-22T10:00:00Z",
            90_000,
            "Suzuka Circuit",
            vec![
                sample_at(0, 15.0),
                sample_at(500, 25.0),
                sample_at(1000, 35.0),
            ],
        );
        with_app(paths, |entity, cx| {
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.library.len(), 2);
                let rows = app.library_rows(cx);
                assert_eq!(rows[0].lap_id, "lap-newer");
                assert_eq!(rows[1].lap_id, "lap-older");
            });
            simulate_keys(cx, "down");
            entity.read_with(cx, |app, _| assert_eq!(app.library_selected, 1));
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                let player = app.player.as_ref().expect("player should open");
                assert_eq!(player.lap_id, "lap-older");
                assert_eq!(player.clock.lap_time_ms, 0);
                assert_eq!(player.samples.len(), 3);
                assert!(player.stats.is_some());
            });
            simulate_keys(cx, "space");
            cx.run_until_parked();
            entity.read_with(cx, |app, _| {
                assert!(app.player.as_ref().unwrap().clock.playing);
            });
            simulate_keys(cx, "right");
            entity.read_with(cx, |app, _| {
                let player = app.player.as_ref().unwrap();
                assert!(!player.clock.playing);
                assert_eq!(player.clock.lap_time_ms, 100);
            });
            simulate_keys(cx, "b");
            entity.read_with(cx, |app, _| assert!(app.player.is_none()));
        });
    }

    #[test]
    fn swap_empty_library_state_and_newest_selection() {
        let paths = temp_paths("empty");
        with_app(paths.clone(), |entity, cx| {
            entity.read_with(cx, |app, cx| {
                assert!(app.library.is_empty());
                assert!(app.library_rows(cx).is_empty());
            });
            simulate_keys(cx, "secondary-4");
            entity.read_with(cx, |app, _| {
                assert!(matches!(app.section, Section::Settings))
            });
            simulate_keys(cx, "secondary-3");
            entity.read_with(cx, |app, _| assert!(matches!(app.section, Section::Record)));
            simulate_keys(cx, "secondary-1");
            entity.read_with(cx, |app, _| {
                assert!(matches!(app.section, Section::Library))
            });
        });
    }

    #[test]
    fn overlays_open_and_close_with_keyboard() {
        let paths = temp_paths("overlays");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-k");
            entity.read_with(cx, |app, _| assert_eq!(app.overlay, Some(Overlay::Palette)));
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| assert_eq!(app.overlay, None));

            simulate_keys(cx, "f1");
            entity.read_with(cx, |app, _| assert_eq!(app.overlay, Some(Overlay::Help)));
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| assert_eq!(app.overlay, None));

            simulate_keys(cx, "i");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive))
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| assert_eq!(app.overlay, None));
        });
    }

    #[test]
    fn quit_warning_copy_matches_contract() {
        assert_eq!(QuitWarningKind::Quit.title(), "Quit while connected?");
        assert_eq!(
            QuitWarningKind::Quit.copy(),
            "Quitting disconnects from the PS5 and cancels any pending capture."
        );
        assert_eq!(QuitWarningKind::Quit.confirm_label(), "Quit");
        assert_eq!(
            QuitWarningKind::CloseWindow.copy(),
            "Closing LapCraft disconnects from the PS5 and cancels any pending capture."
        );
        assert_eq!(QuitWarningKind::CloseWindow.confirm_label(), "Close");
    }

    #[test]
    fn quit_warning_cancel_preserves_capture_and_confirm_stops_runtime() {
        let paths = temp_paths("quit-warning");
        let runtime = Arc::new(CaptureRuntime::new());
        let (sender, receiver) = std::sync::mpsc::channel();
        let config = CaptureConfig::new(
            "127.0.0.1".parse().unwrap(),
            &paths.data_dir,
            Arc::new(Catalog::new()),
        );
        runtime
            .start_with(config, |_| Ok(CaptureHandle::detached(receiver)))
            .unwrap();
        sender
            .send(CaptureEvent::State(lapcraft_app::TelemetryUiState {
                connected: true,
                capture_state: lapcraft_domain::CaptureState::Capturing,
                ..Default::default()
            }))
            .unwrap();
        runtime.refresh_state();
        sender
            .send(CaptureEvent::LapSaved {
                lap_id: "lap-pending".to_owned(),
                lap_time_ms: 90_000,
            })
            .unwrap();
        with_app_runtime(paths, runtime.clone(), |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_quit_warning(QuitWarningKind::Quit, window, cx)
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::QuitWarning));
                assert_eq!(app.quit_warning, Some(QuitWarningKind::Quit));
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.quit_warning, None);
            });
            assert!(runtime.is_running());
            assert!(runtime.snapshot().connected);
            assert_eq!(
                runtime.snapshot().capture_state,
                lapcraft_domain::CaptureState::Capturing
            );
            let events = runtime.poll_events();
            assert!(events.iter().any(|event| matches!(
                event,
                CaptureEvent::LapSaved { lap_id, lap_time_ms }
                    if lap_id == "lap-pending" && *lap_time_ms == 90_000
            )));

            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_quit_warning(QuitWarningKind::Quit, window, cx)
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| assert_eq!(app.overlay, None));
            assert!(!runtime.is_running());
            assert!(!runtime.snapshot().connected);
            assert_eq!(
                runtime.snapshot().capture_state,
                lapcraft_domain::CaptureState::Idle
            );
        });
    }

    #[test]
    fn close_warning_cancel_keeps_capture_and_confirm_allows_close() {
        let paths = temp_paths("close-warning");
        let runtime = Arc::new(CaptureRuntime::new());
        let (sender, receiver) = std::sync::mpsc::channel();
        let config = CaptureConfig::new(
            "127.0.0.1".parse().unwrap(),
            &paths.data_dir,
            Arc::new(Catalog::new()),
        );
        runtime
            .start_with(config, |_| Ok(CaptureHandle::detached(receiver)))
            .unwrap();
        sender
            .send(CaptureEvent::State(lapcraft_app::TelemetryUiState {
                connected: true,
                ..Default::default()
            }))
            .unwrap();
        runtime.refresh_state();
        with_app_runtime(paths, runtime.clone(), |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_quit_warning(QuitWarningKind::CloseWindow, window, cx)
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::QuitWarning));
                assert_eq!(app.quit_warning, Some(QuitWarningKind::CloseWindow));
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
            });
            assert!(runtime.is_running());
            assert!(runtime.snapshot().connected);

            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_quit_warning(QuitWarningKind::CloseWindow, window, cx)
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
            });
            assert!(!runtime.is_running());
        });
    }

    #[test]
    fn palette_quit_routes_through_quit_request() {
        let paths = temp_paths("palette-quit");
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_services(services.clone(), window, cx)
        });
        simulate_keys(cx, "secondary-k");
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| {
                app.palette_field
                    .update(cx, |field, cx| field.set_text("Quit LapCraft", window, cx));
            });
        });
        simulate_keys(cx, "enter");
        assert_eq!(
            services.try_recv_command(),
            Some(ShellCommand::QuitRequested)
        );
    }

    #[test]
    fn delete_confirmation_removes_selected_lap() {
        let paths = temp_paths("delete");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            90_000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        with_app(paths.clone(), |entity, cx| {
            simulate_keys(cx, "delete");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ConfirmDelete))
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.overlay, None);
                assert!(app.library.is_empty());
                assert!(app.library_rows(cx).is_empty());
            });
            assert!(LapStore::new(&paths.data_dir).summaries(None).is_empty());
        });
    }

    #[test]
    fn settings_persist_units_and_ps5_address() {
        let paths = temp_paths("settings");
        let config_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            let ps5_focus = entity.read_with(cx, |app, cx| app.ps5_field.read(cx).focus_handle());
            cx.update(|window, cx| window.focus(&ps5_focus, cx));
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.ps5_field
                        .update(cx, |field, cx| field.set_text("192.168.1.50", window, cx));
                });
            });
            simulate_keys(cx, "enter");
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field
                        .update(cx, |field, cx| field.set_text("imperial", window, cx));
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.settings.ps5_ip, "192.168.1.50");
                assert!(app.settings.imperial_units);
            });
            let saved = Settings::load(&config_path);
            assert_eq!(saved.ps5_ip, "192.168.1.50");
            assert!(saved.imperial_units);
        });
    }

    #[test]
    fn palette_lists_replay_commands() {
        let replay = filter_palette("replay");
        assert_eq!(replay.len(), 23);
        assert!(replay.contains(&PaletteCommand::OpenReplay));
        assert!(replay.contains(&PaletteCommand::SaveReplayClip));
        assert!(replay.contains(&PaletteCommand::DiscardPendingClip));
        assert!(replay.contains(&PaletteCommand::UploadReplay));
        assert!(replay.contains(&PaletteCommand::DownloadReplay));
        assert!(replay.contains(&PaletteCommand::CancelUpload));
        assert!(replay.contains(&PaletteCommand::CancelDownload));
    }

    #[test]
    fn replay_state_gates_save_and_handles_manual_frames() {
        use crate::replay_state::{AutoSyncState, ReplayScreenState};
        use lapcraft_domain::clip::SyncCheck;

        let mut record = LapRecord::new("2026-11-22T10:00:00Z", 1000);
        record.start_tick_nanos = 0;
        record.end_tick_nanos = 1_000_000_000;
        let samples = vec![sample_at(0, 10.0), sample_at(1000, 20.0)];
        let settings = Settings::default();
        let mut state = ReplayScreenState::new("lap-1", record, samples, false, &settings);
        assert!(!state.save_enabled());
        state.on_source_prepared(
            2000,
            33_333,
            (0..61).map(|index| index * 33_333).collect(),
            false,
        );
        assert_eq!(state.auto_sync, AutoSyncState::Reading);
        assert!(!state.save_enabled());
        state.set_start_ms(500);
        assert_eq!(state.auto_sync, AutoSyncState::Manual);
        assert_eq!(state.lap_start_ms, Some(500));
        let range = state.trim_range().unwrap();
        assert_eq!(range.start_ms, 500);
        assert_eq!(range.end_ms, 1500);
        assert_eq!(state.sync_check(), Some(SyncCheck::Ok));
        assert!(state.save_enabled());
        state.step_frames(1);
        assert_eq!(state.lap_start_ms, Some(533));
        state.on_source_prepared(
            900,
            33_333,
            (0..28).map(|index| index * 33_333).collect(),
            false,
        );
        state.set_start_ms(0);
        assert!(state.trim_range().is_none());
        assert!(!state.save_enabled());
        assert!(
            state
                .sync_message()
                .unwrap()
                .contains("shorter than the lap")
        );
        state.cycle_preset();
        assert_eq!(state.replay_preset, ReplayPreset::Compact);
        state.toggle_resolution();
        assert_eq!(state.replay_resolution, ReplayResolution::Hd);
        state.toggle_codec();
        assert_eq!(state.replay_codec, ReplayCodec::H264);
        state.cycle_keyframes();
        assert_eq!(state.replay_keyframes, ReplayKeyframes::Fast);
        state.cycle_audio();
        assert_eq!(state.replay_audio, ReplayAudio::Mono);
        let (estimated, original) = state.estimates(1_000_000);
        assert!(estimated > 0);
        assert!(original > 0);
    }

    #[test]
    fn replay_events_update_screen_and_close_on_save() {
        use crate::replay_state::{AutoSyncState, ReplayScreenState};
        use lapcraft_app::{HudSyncOutcome, ReplayEvent, ReplaySaveOutcome};

        let paths = temp_paths("replay-events");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        with_app(paths, |entity, cx| {
            entity.update(cx, |app, cx| {
                let record = app.store.load("lap-1").unwrap();
                let samples = app.store.read_samples("lap-1").unwrap();
                app.replay_screen = Some(ReplayScreenState::new(
                    "lap-1",
                    record,
                    samples,
                    false,
                    &app.settings,
                ));
                app.handle_replay_event(
                    ReplayEvent::SourcePrepared {
                        lap_id: "lap-1".to_owned(),
                        duration_ms: 2000,
                        frame_duration_us: 33_333,
                        frame_times: (0..61).map(|index| index * 33_333).collect(),
                        had_clip: false,
                    },
                    cx,
                );
                assert!(app.replay_screen.as_ref().unwrap().source_ready);
                app.handle_replay_event(
                    ReplayEvent::SyncProgress {
                        lap_id: "lap-1".to_owned(),
                        done: 1,
                        total: 20,
                    },
                    cx,
                );
                app.handle_replay_event(
                    ReplayEvent::SyncFinished {
                        lap_id: "lap-1".to_owned(),
                        outcome: Some(HudSyncOutcome {
                            start_ms: 500,
                            inliers: 5,
                            total: 6,
                            rms_ms: 2.0,
                            keyframes: false,
                        }),
                    },
                    cx,
                );
                let screen = app.replay_screen.as_ref().unwrap();
                assert_eq!(screen.lap_start_ms, Some(500));
                assert!(matches!(screen.auto_sync, AutoSyncState::Hud(_)));
                assert_eq!(screen.sync_done, 1);
                assert_eq!(screen.sync_total, 20);
                app.handle_replay_event(
                    ReplayEvent::SaveFinished {
                        lap_id: "lap-1".to_owned(),
                        outcome: ReplaySaveOutcome::Saved {
                            compact_failed: true,
                        },
                    },
                    cx,
                );
                assert!(app.replay_screen.is_none());
                assert!(
                    app.notice
                        .as_ref()
                        .unwrap()
                        .text
                        .contains("Compaction failed")
                );
            });
        });
    }

    #[test]
    fn replay_shortcuts_step_quality_discard_and_back() {
        use crate::replay_state::{AutoSyncState, ReplayScreenState};

        let paths = temp_paths("replay-keys");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        with_app(paths, |entity, cx| {
            entity.update(cx, |app, _| {
                let record = app.store.load("lap-1").unwrap();
                let samples = app.store.read_samples("lap-1").unwrap();
                let mut screen =
                    ReplayScreenState::new("lap-1", record, samples, false, &app.settings);
                screen.on_source_prepared(
                    2000,
                    33_333,
                    (0..61).map(|index| index * 33_333).collect(),
                    false,
                );
                screen.start_manual();
                app.replay_screen = Some(screen);
            });
            simulate_keys(cx, "right");
            entity.read_with(cx, |app, _| {
                let screen = app.replay_screen.as_ref().unwrap();
                assert!(matches!(screen.auto_sync, AutoSyncState::Manual));
                assert_eq!(screen.lap_start_ms, Some(33));
            });
            simulate_keys(cx, "p");
            entity.read_with(cx, |app, _| {
                assert_eq!(
                    app.replay_screen.as_ref().unwrap().replay_preset,
                    ReplayPreset::Compact
                );
            });
            simulate_keys(cx, "a");
            entity.read_with(cx, |app, _| {
                assert!(app.replay_screen.as_ref().unwrap().quality_expanded);
            });
            simulate_keys(cx, "d");
            entity.read_with(cx, |app, _| {
                assert!(app.replay_screen.as_ref().unwrap().confirming_discard);
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| {
                assert!(!app.replay_screen.as_ref().unwrap().confirming_discard);
            });
            simulate_keys(cx, "d");
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| assert!(app.replay_screen.is_none()));
        });
    }

    #[test]
    fn settings_replay_defaults_change_from_the_palette_and_persist() {
        let paths = temp_paths("settings-replay");
        let config_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            cx.run_until_parked();
            entity.read_with(cx, |app, _| {
                assert_eq!(app.settings.replay_preset, ReplayPreset::Balanced);
            });
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("cycle default replay preset", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.settings.replay_preset, ReplayPreset::Compact);
            });
            let saved = Settings::load(&config_path);
            assert_eq!(saved.replay_preset, ReplayPreset::Compact);
        });
    }

    #[test]
    fn replay_screen_renders_probes_quality_and_review() {
        use crate::replay_state::ReplayScreenState;
        use crate::replay_state::to_render_image;
        use lapcraft_app::HudProbeView;
        use lapcraft_media::FrameImage;

        let paths = temp_paths("replay-render");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        with_app(paths, |entity, cx| {
            entity.update(cx, |app, cx| {
                let record = app.store.load("lap-1").unwrap();
                let samples = app.store.read_samples("lap-1").unwrap();
                let mut screen =
                    ReplayScreenState::new("lap-1", record, samples, false, &app.settings);
                screen.on_source_prepared(
                    2000,
                    33_333,
                    (0..61).map(|index| index * 33_333).collect(),
                    false,
                );
                screen.set_start_ms(500);
                screen.sync_done = 20;
                screen.sync_total = 20;
                screen.quality_expanded = true;
                let frame = FrameImage {
                    timestamp_ms: 500,
                    width: 2,
                    height: 2,
                    rgba: [255u8, 0, 0, 255].repeat(4),
                };
                screen.probes.push(HudProbeView {
                    clip_ms: 500,
                    timer_ms: Some(500),
                    score: 0.8,
                    margin: 0.2,
                    thumb: Some(frame.clone()),
                    crop: Some(frame.clone()),
                });
                if let Some(image) = to_render_image(frame) {
                    app.replay_images.thumbs.insert(500, image.clone());
                    app.replay_images.crops.insert(500, image.clone());
                    app.replay_images.start_still = Some(image.clone());
                    app.replay_images.end_still = Some(image);
                }
                app.replay_screen = Some(screen);
                cx.notify();
            });
            cx.run_until_parked();
            entity.update(cx, |app, cx| app.open_replay_review(cx));
            cx.run_until_parked();
            entity.read_with(cx, |app, _| {
                let screen = app.replay_screen.as_ref().unwrap();
                assert_eq!(screen.review_index, Some(0));
            });
            entity.update(cx, |app, cx| app.close_replay_top(cx));
            cx.run_until_parked();
            entity.read_with(cx, |app, _| {
                assert_eq!(app.replay_screen.as_ref().unwrap().review_index, None);
            });
        });
    }

    #[test]
    fn replay_key_resumes_pending_clip_from_library() {
        let paths = temp_paths("replay-resume");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        fs::write(
            LapStore::new(&paths.data_dir)
                .lap_dir("lap-1")
                .unwrap()
                .join("source.mp4"),
            b"not-a-video",
        )
        .unwrap();
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "r");
            entity.read_with(cx, |app, _| {
                let screen = app.replay_screen.as_ref().expect("replay screen opens");
                assert_eq!(screen.lap_id, "lap-1");
                assert!(app.replay_job.is_some());
            });
            entity.update(cx, |app, _| app.close_replay_screen());
        });
    }

    #[test]
    fn replay_frames_convert_rgba_to_bgra_for_gpui() {
        let playback = lapcraft_playback::PlaybackFrame {
            timestamp: Duration::ZERO,
            width: 1,
            height: 1,
            data: vec![255, 0, 0, 255],
        };
        let image = playback_frame_to_image(playback).unwrap();
        assert_eq!(image.as_bytes(0), Some(&[0, 0, 255, 255][..]));

        let still = lapcraft_media::FrameImage {
            timestamp_ms: 0,
            width: 1,
            height: 1,
            rgba: vec![0, 0, 255, 255],
        };
        let image = crate::replay_state::to_render_image(still).unwrap();
        assert_eq!(image.as_bytes(0), Some(&[255, 0, 0, 255][..]));
    }

    #[test]
    fn ruler_drag_reverses_direction_and_snaps_to_frames() {
        assert_eq!(
            ruler_drag_target(10_000, 100.0, 1000.0, 60_000, 90_000),
            3993
        );
        assert_eq!(
            ruler_drag_target(10_000, -100.0, 1000.0, 60_000, 90_000),
            16_005
        );
        assert_eq!(ruler_drag_target(1000, 5000.0, 1000.0, 60_000, 90_000), 0);
        assert_eq!(
            ruler_drag_target(89_000, -5000.0, 1000.0, 60_000, 90_000),
            90_000
        );
    }

    #[test]
    fn ruler_labels_and_speed_steps_match_playback() {
        assert_eq!(format_ruler_label(0), "0:00.0");
        assert_eq!(format_ruler_label(12_345), "0:12.3");
        assert_eq!(format_ruler_label(90_000), "1:30.0");
        assert_eq!(playback_speed_index(0.5), 0);
        assert_eq!(playback_speed_index(1.0), 1);
        assert_eq!(playback_speed_index(1.5), 2);
        assert_eq!(playback_speed_index(2.0), 3);
    }

    #[test]
    fn map_stays_centered_without_follow() {
        assert_eq!(map_anchor(false, Some((0.1, 0.9))), (0.5, 0.5));
        assert_eq!(map_anchor(true, Some((0.1, 0.9))), (0.1, 0.9));
        assert_eq!(map_anchor(true, None), (0.5, 0.5));
    }

    #[test]
    fn follow_map_shows_driver_perspective_ahead() {
        let series = vec![(0.1, 0.1), (0.5, 0.5), (0.9, 0.9)];
        let cursor = MapCursor {
            point: (0.5, 0.5),
            heading: 0.0,
            speed_mps: 30.0,
        };
        let projection = MapProjection::new(
            320.0,
            210.0,
            14.0,
            &series,
            Some(cursor),
            MapOptions {
                follow: true,
                centered_follow: false,
                track_span: 500.0,
            },
        );
        let anchor = projection.point(cursor.point.0, cursor.point.1);
        assert!((anchor.0 - 160.0).abs() < 0.001);
        assert!((anchor.1 - 210.0 * MAP_FOLLOW_ANCHOR_Y).abs() < 0.001);
        let ahead = projection.point(cursor.point.0 + 0.1, cursor.point.1);
        assert!((ahead.0 - anchor.0).abs() < 0.001);
        assert!(ahead.1 < anchor.1);
        let right = projection.point(cursor.point.0, cursor.point.1 - 0.1);
        assert!(right.0 > anchor.0);
        assert!((right.1 - anchor.1).abs() < 0.001);
        let ahead_depth = anchor.1 - ahead.1;
        let right_width = right.0 - anchor.0;
        assert!((ahead_depth / right_width - MAP_DEPTH_SCALE).abs() < 0.001);
    }

    #[test]
    fn follow_map_centres_in_compare_mode() {
        let series = vec![(0.1, 0.1), (0.5, 0.5), (0.9, 0.9)];
        let cursor = MapCursor {
            point: (0.5, 0.5),
            heading: 0.0,
            speed_mps: 30.0,
        };
        let projection = MapProjection::new(
            320.0,
            210.0,
            14.0,
            &series,
            Some(cursor),
            MapOptions {
                follow: true,
                centered_follow: true,
                track_span: 500.0,
            },
        );
        let anchor = projection.point(cursor.point.0, cursor.point.1);
        assert!((anchor.0 - 160.0).abs() < 0.001);
        assert!((anchor.1 - 105.0).abs() < 0.001);
    }

    #[test]
    fn player_map_cursor_uses_travel_heading() {
        let mut record = LapRecord::new("2026-11-22T10:00:00Z", 1000);
        record.start_tick_nanos = 0;
        record.end_tick_nanos = 1_000_000_000;
        let mut first = sample_at(0, 30.0);
        first.position_x = 0.0;
        first.position_z = 0.0;
        let mut second = sample_at(1000, 30.0);
        second.position_x = 100.0;
        second.position_z = -50.0;
        let player = PlayerState::load("lap-1", record, vec![first, second], false);
        assert!(player.map_follow);
        let cursor = player.map_cursor_at(0).unwrap();
        let expected = 0.5f32.atan2(1.0);
        assert!((cursor.heading - expected).abs() < 0.001);
    }

    #[test]
    fn track_points_clamp_outside_the_map_bounds() {
        let mut record = LapRecord::new("2026-11-22T10:00:00Z", 1000);
        record.start_tick_nanos = 0;
        record.end_tick_nanos = 1_000_000_000;
        let mut sample = sample_at(0, 10.0);
        sample.position_x = 100.0;
        sample.position_z = -100.0;
        let player = PlayerState::load("lap-1", record, vec![sample.clone()], false);
        let (x, y) = player.track_point_of(&sample);
        assert!((0.0..=1.0).contains(&x));
        assert!((0.0..=1.0).contains(&y));
    }

    #[test]
    fn player_visuals_handle_empty_and_present_samples() {
        let mut record = LapRecord::new("2026-11-22T10:00:00Z", 1000);
        record.start_tick_nanos = 0;
        record.end_tick_nanos = 1_000_000_000;
        let empty = build_visuals(&[], 0, 1_000_000_000, 1000);
        assert!(empty.speed.is_empty());
        assert!(empty.gear.is_empty());
        assert!(empty.track.is_empty());

        let mut samples = vec![
            sample_at(0, 10.0),
            sample_at(500, 20.0),
            sample_at(1000, 30.0),
        ];
        samples[1].gear = 3;
        samples[2].gear = 6;
        let visuals = build_visuals(&samples, 0, 1_000_000_000, 1000);
        assert_eq!(visuals.speed.len(), 3);
        assert!((visuals.speed[2].1 - 1.0).abs() < 0.0001);
        assert_eq!(visuals.gear.len(), 3);
        assert!((visuals.gear[2].1 - 1.0).abs() < 0.0001);
        assert!((visuals.gear[1].1 - 0.5).abs() < 0.0001);
        let player = PlayerState::load("lap-1", record, samples, false);
        assert_eq!(player.cursor_fraction(), 0.0);
        assert!((player.current_sample().unwrap().speed_mps - 10.0).abs() < 0.001);
    }
    #[test]
    fn compare_reference_cursor_uses_lap_progress_without_alignment() {
        let mut primary = Vec::new();
        let mut reference = Vec::new();
        for index in 0..=10 {
            let mut left = Sample::test_sample(index * 100_000_000, 1, index as i32);
            left.position_x = index as f32 * 10.0;
            primary.push(left);
            let mut right = Sample::test_sample(index * 90_000_000, 1, index as i32);
            right.position_x = index as f32 * 10.0;
            reference.push(right);
        }
        let primary_table = TrackProgress::table(&primary, 0);
        let reference_table = TrackProgress::table(&reference, 0);
        let cursor = compare_reference_cursor(
            primary_table.as_ref(),
            500,
            reference_table.as_ref(),
            900,
            None,
        );
        assert!((cursor - 450).abs() <= 2);
    }

    #[test]
    fn compare_charts_align_reference_and_share_scales() {
        let mut primary_record = LapRecord::new("2026-11-22T10:00:00Z", 1000);
        primary_record.start_tick_nanos = 0;
        primary_record.end_tick_nanos = 1_000_000_000;
        let mut reference_record = LapRecord::new("2026-11-22T10:00:00Z", 1000);
        reference_record.start_tick_nanos = 0;
        reference_record.end_tick_nanos = 500_000_000;
        let mut primary_samples = Vec::new();
        let mut reference_samples = Vec::new();
        for index in 0..=10 {
            let mut primary_sample = Sample::test_sample(index * 100_000_000, 1, index as i32);
            primary_sample.position_x = index as f32 * 10.0;
            primary_sample.speed_mps = if index == 10 { 20.0 } else { 10.0 };
            primary_sample.rpm = 5000.0;
            primary_sample.gear = 3;
            primary_samples.push(primary_sample);
            let mut reference_sample = Sample::test_sample(index * 50_000_000, 1, index as i32);
            reference_sample.position_x = index as f32 * 10.0;
            reference_sample.speed_mps = 10.0;
            reference_sample.rpm = 2500.0;
            reference_sample.gear = 2;
            reference_samples.push(reference_sample);
        }
        let primary = PlayerState::load("lap-1", primary_record, primary_samples, false);
        let reference = PlayerState::load("lap-2", reference_record, reference_samples, false);
        let primary_table = TrackProgress::table(&primary.samples, primary.start_nanos);
        let reference_table = TrackProgress::table(&reference.samples, reference.start_nanos);
        let alignment =
            TrackProgress::align(&primary.samples, &reference.samples, reference.start_nanos);
        let charts = build_compare_charts(
            &primary,
            &reference,
            alignment.as_ref(),
            primary_table.as_ref(),
            reference_table.as_ref(),
        );
        let primary_speed_max = charts
            .speed
            .primary
            .iter()
            .map(|point| point.1)
            .fold(0.0f32, f32::max);
        let reference_speed_max = charts
            .speed
            .reference
            .iter()
            .map(|point| point.1)
            .fold(0.0f32, f32::max);
        assert!((primary_speed_max - 1.0).abs() < 0.001);
        assert!((reference_speed_max - 0.5).abs() < 0.001);
        let reference_last = charts.speed.reference.last().unwrap();
        assert!((reference_last.0 - 1.0).abs() < 0.001);
        assert!(
            charts
                .rpm
                .primary
                .iter()
                .all(|point| (0.0..=1.0).contains(&point.1))
        );
        assert!(
            charts
                .gear
                .reference
                .iter()
                .all(|point| (0.0..=1.0).contains(&point.0))
        );
    }

    #[test]
    fn library_compare_mode_picks_primary_and_reference_in_scope() {
        let paths = temp_paths("compare-pick");
        for (index, (id, track, time)) in [
            ("lap-newer", "Suzuka Circuit", 21_000i64),
            ("lap-older", "Suzuka Circuit", 20_000i64),
            ("lap-other", "Monza", 19_000i64),
        ]
        .into_iter()
        .enumerate()
        {
            let samples = vec![sample_at(0, 10.0), sample_at(time, 20.0)];
            save_lap(
                &paths,
                id,
                &format!("2026-11-2{}T10:00:00Z", index + 1),
                1000,
                track,
                samples,
            );
        }
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "k");
            entity.read_with(cx, |app, cx| {
                assert!(app.compare_mode);
                assert_eq!(app.library_rows(cx).len(), 3);
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.compare_primary_id.as_deref(), Some("lap-other"));
                assert_eq!(app.library_rows(cx).len(), 0);
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| {
                assert!(!app.compare_mode);
                assert!(app.compare_primary_id.is_none());
            });
            simulate_keys(cx, "k");
            simulate_keys(cx, "down");
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.compare_primary_id.as_deref(), Some("lap-older"));
                let rows = app.library_rows(cx);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].lap_id, "lap-newer");
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert!(!app.compare_mode);
                let compare = app.compare.as_ref().expect("compare should open");
                assert_eq!(compare.primary.lap_id, "lap-older");
                assert_eq!(compare.reference.lap_id, "lap-newer");
                assert!(compare.reference.replay.is_none());
            });
            cx.run_until_parked();
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| assert!(app.compare.is_none()));
        });
    }
    #[test]
    fn compare_uses_two_replay_decoders_and_mutes_the_reference() {
        let paths = temp_paths("compare-replay");
        for (id, x_offset) in [("lap-a", 0.0), ("lap-b", 0.0)] {
            let mut samples = Vec::new();
            for index in 0..=10 {
                let mut sample = Sample::test_sample(index * 100_000_000, 1, index as i32);
                sample.position_x = x_offset + index as f32 * 10.0;
                sample.speed_mps = 20.0 + index as f32;
                samples.push(sample);
            }
            save_lap(
                &paths,
                id,
                "2026-11-22T10:00:00Z",
                1000,
                "Suzuka Circuit",
                samples,
            );
            let store = LapStore::new(&paths.data_dir);
            let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4");
            store.attach_trimmed_clip(id, &fixture, 100).unwrap();
        }
        with_app(paths, |entity, cx| {
            entity.update(cx, |app, cx| {
                app.open_compare("lap-a", "lap-b", cx);
            });
            cx.run_until_parked();
            entity.read_with(cx, |app, _| {
                let compare = app.compare.as_ref().expect("compare should open");
                assert!(compare.primary.replay.is_some());
                assert!(compare.reference.replay.is_some());
                assert!(!compare.reference.replay.as_ref().unwrap().has_audio());
                assert!(compare.primary_table.is_some());
                assert!(compare.reference_table.is_some());
                assert!(compare.alignment.is_some());
                assert_eq!(compare.reference_cursor_ms, 0);
            });
        });
    }
    #[test]
    fn corrupt_replay_falls_back_to_synthetic_playback() {
        let paths = temp_paths("corrupt-replay");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        fs::write(paths.data_dir.join("laps/lap-1/replay.mp4"), b"not a video").unwrap();
        with_app(paths, |entity, cx| {
            entity.update(cx, |app, cx| app.open_lap("lap-1", cx));
            entity.read_with(cx, |app, _| {
                let player = app.player.as_ref().expect("player should open");
                assert!(player.has_replay);
                assert!(player.replay.is_none());
                assert!(
                    player
                        .replay_error
                        .as_deref()
                        .is_some_and(|message| message.contains("Replay could not be opened"))
                );
            });
            simulate_keys(cx, "space");
            entity.read_with(cx, |app, _| {
                assert!(app.player.as_ref().unwrap().clock.playing);
            });
            simulate_keys(cx, "right");
            entity.read_with(cx, |app, _| {
                let player = app.player.as_ref().unwrap();
                assert!(!player.clock.playing);
                assert_eq!(player.clock.lap_time_ms, 100);
            });
        });
    }
    #[test]
    fn edit_lap_commits_metadata_without_dismissing_and_persists() {
        let paths = temp_paths("edit-lap");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "e");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::EditLap));
                assert_eq!(app.edit_lap_id.as_deref(), Some("lap-1"));
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.edit_track_field
                        .update(cx, |field, cx| field.set_text("Spa", window, cx));
                    app.edit_driver_field
                        .update(cx, |field, cx| field.set_text("driver-1", window, cx));
                    app.edit_event_field
                        .update(cx, |field, cx| field.set_text("Daily A", window, cx));
                    app.edit_event_kind = EventKind::TimeTrial;
                });
            });
            simulate_keys(cx, "secondary-shift-t");
            simulate_keys(cx, "secondary-shift-c");
            simulate_keys(cx, "secondary-shift-b");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.edit_tyre, Some(TyreCompound::ComfortHard));
                assert_eq!(app.edit_tcs, Some(0));
                assert_eq!(app.edit_brake_balance, Some(-5));
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::EditLap));
                assert!(app.notice.as_ref().unwrap().text.contains("saved"));
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| {
                assert!(app.overlay.is_none());
                assert_eq!(app.edit_lap_id, None);
                let record = app.store.load("lap-1").unwrap();
                assert_eq!(record.track_label, "Spa");
                assert_eq!(record.driver_psn_id.as_deref(), Some("driver-1"));
                assert_eq!(record.event.as_ref().unwrap().label, "Daily A");
                assert_eq!(record.event.as_ref().unwrap().kind, EventKind::TimeTrial);
                assert_eq!(record.tyre, Some(TyreCompound::ComfortHard));
                assert_eq!(record.tcs, Some(0));
                assert_eq!(record.brake_balance, Some(-5));
            });
        });
    }

    #[test]
    fn fetched_lap_edit_is_rejected_and_developer_unlock_persists() {
        let paths = temp_paths("edit-readonly");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let store = LapStore::new(&paths.data_dir);
        let mut record = store.load("lap-1").unwrap();
        record.origin = LapOrigin::Fetched;
        store.save("lap-1", &record).unwrap();
        let config_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "e");
            entity.read_with(cx, |app, _| {
                assert!(app.overlay.is_none());
                assert!(app.notice.as_ref().unwrap().text.contains("read-only"));
            });
            entity.update(cx, |app, cx| {
                for _ in 0..7 {
                    app.tap_version(cx);
                }
            });
            entity.read_with(cx, |app, _| {
                assert!(app.settings.developer_tools);
            });
            assert!(Settings::load(&config_path).developer_tools);
        });
    }

    #[test]
    fn export_overlay_selection_is_keyboard_operable() {
        let paths = temp_paths("export-select");
        for (index, id) in ["lap-a", "lap-b"].into_iter().enumerate() {
            save_lap(
                &paths,
                id,
                &format!("2026-11-2{}T10:00:00Z", index + 1),
                1000,
                "Suzuka Circuit",
                vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
            );
        }
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-e");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ExportArchive));
                assert_eq!(app.export_selected.len(), 2);
            });
            simulate_keys(cx, "space");
            entity.read_with(cx, |app, _| assert_eq!(app.export_selected.len(), 1));
            simulate_keys(cx, "secondary-shift-a");
            entity.read_with(cx, |app, _| assert!(app.export_selected.is_empty()));
            simulate_keys(cx, "secondary-a");
            entity.read_with(cx, |app, _| assert_eq!(app.export_selected.len(), 2));
            simulate_keys(cx, "down");
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| assert_eq!(app.export_selected.len(), 1));
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| assert!(app.overlay.is_none()));
        });
    }
    #[test]
    fn export_archive_save_dialog_writes_selected_laps() {
        let paths = temp_paths("export-dialog");
        let target = paths.cache_dir.join("exported-library.zip");
        let import_root = paths.cache_dir.join("imported");
        for (index, (id, track, time)) in [
            ("lap-newer", "Suzuka Circuit", 21_000i64),
            ("lap-older", "Suzuka Circuit", 20_000i64),
        ]
        .into_iter()
        .enumerate()
        {
            save_lap(
                &paths,
                id,
                &format!("2026-11-2{}T10:00:00Z", index + 1),
                1000,
                track,
                vec![sample_at(0, 10.0), sample_at(time, 20.0)],
            );
        }
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-e");
            entity.update(cx, |app, _| {
                app.export_selected.remove("lap-older");
                app.export_selected_index = 0;
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.start_export_archive(window, cx));
            });
            cx.simulate_new_path_selection({
                let target = target.clone();
                move |_| Some(target.clone())
            });
            for _ in 0..200 {
                cx.run_until_parked();
                cx.update(|window, cx| {
                    entity.update(cx, |app, cx| app.tick(window, cx));
                });
                if target.exists() && entity.read_with(cx, |app, _| app.export_task.is_none()) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(target.is_file(), "archive was not written");
            let bytes = fs::read(&target).unwrap();
            let report = import_archive(&import_root, &bytes).unwrap();
            assert_eq!(report.laps, 1);
            assert_eq!(report.failed, 0);
            assert!(import_root.join("laps/lap-newer/lap.json").is_file());
            assert!(!import_root.join("laps/lap-older").exists());
            entity.read_with(cx, |app, _| {
                assert!(app.overlay.is_none());
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Exported 1 lap"))
                );
            });
        });
    }
    #[test]
    fn export_csv_save_dialog_writes_selected_lap_telemetry() {
        let paths = temp_paths("csv-dialog");
        let target = paths.cache_dir.join("lap.csv");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(500, 20.0)],
        );
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-shift-x");
            cx.simulate_new_path_selection({
                let target = target.clone();
                move |_| Some(target.clone())
            });
            for _ in 0..100 {
                cx.run_until_parked();
                if target.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(target.is_file(), "CSV was not written");
            let text = fs::read_to_string(&target).unwrap();
            assert!(text.starts_with("timeMs,speedMps,speedKph"));
            assert_eq!(text.lines().count(), 3);
            entity.read_with(cx, |app, _| {
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Exported telemetry"))
                );
            });
        });
    }

    #[test]
    fn blank_car_name_resolves_from_the_bundled_catalogue() {
        let paths = temp_paths("car-backfill");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let store = LapStore::new(&paths.data_dir);
        let mut record = store.load("lap-1").unwrap();
        record.car_name.clear();
        record.car_code = 3474;
        store.save("lap-1", &record).unwrap();
        with_app(paths, |entity, cx| {
            entity.read_with(cx, |app, _| {
                let summary = &app.library[0];
                assert!(!summary.car_name.trim().is_empty());
                assert_eq!(
                    app.car_label(summary.car_code, &summary.car_name),
                    summary.car_name
                );
            });
        });
    }

    #[test]
    fn settings_palette_labels_are_unique_and_sentence_case() {
        let labels: Vec<&str> = PaletteCommand::ALL
            .into_iter()
            .map(PaletteCommand::label)
            .collect();
        let unique: HashSet<&str> = labels.iter().copied().collect();
        assert_eq!(unique.len(), labels.len());
        for label in labels {
            assert!(
                label.chars().next().is_some_and(char::is_uppercase),
                "label should start uppercase: {label}"
            );
            assert!(!label.contains('\u{2014}') && !label.contains('\u{2013}'));
            assert!(!label.contains('\u{201c}') && !label.contains('\u{201d}'));
            assert!(!label.contains('\u{2018}') && !label.contains('\u{2019}'));
        }
        for command in [
            PaletteCommand::ToggleEventTags,
            PaletteCommand::RefreshEvents,
            PaletteCommand::SaveOwnerPsn,
            PaletteCommand::ClearOwnerProfile,
            PaletteCommand::RefreshOwnerProfile,
            PaletteCommand::SaveGridStatsKey,
            PaletteCommand::ClearGridStatsKey,
            PaletteCommand::RefreshStaleProfiles,
            PaletteCommand::SelectNextSavedProfile,
            PaletteCommand::SelectPreviousSavedProfile,
            PaletteCommand::RefreshSelectedSavedProfile,
            PaletteCommand::RemoveSelectedSavedProfile,
            PaletteCommand::CycleDefaultSpeed,
            PaletteCommand::CycleChartWindow,
            PaletteCommand::ToggleOpenEditAfterCapture,
            PaletteCommand::CycleLibraryGrouping,
            PaletteCommand::CopyDiagnostics,
            PaletteCommand::ImportArchivesFromSettings,
            PaletteCommand::ExportArchiveFromSettings,
            PaletteCommand::ToggleAnalyticsInternal,
            PaletteCommand::OpenGridStats,
            PaletteCommand::OpenGranTurismo,
        ] {
            assert!(PaletteCommand::ALL.contains(&command));
        }
    }

    #[test]
    fn settings_display_controls_cycle_and_persist() {
        let paths = temp_paths("settings-display");
        let config_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.settings.default_playback_speed, 1.0);
                assert_eq!(app.settings.chart_window_seconds, 5);
            });
            simulate_keys(cx, "shift-v");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.settings.default_playback_speed, 1.5);
            });
            let mut speeds = vec![1.5];
            for _ in 0..3 {
                entity.update(cx, |app, cx| app.cycle_default_speed(cx));
                speeds.push(entity.read_with(cx, |app, _| app.settings.default_playback_speed));
            }
            assert_eq!(speeds, vec![1.5, 2.0, 0.5, 1.0]);
            entity.update(cx, |app, cx| app.set_chart_window(2, cx));
            let mut windows = vec![2];
            for _ in 0..4 {
                entity.update(cx, |app, cx| app.cycle_chart_window(cx));
                windows.push(entity.read_with(cx, |app, _| app.settings.chart_window_seconds));
            }
            assert_eq!(windows, vec![2, 3, 5, 10, 2]);
            simulate_keys(cx, "u");
            simulate_keys(cx, "shift-h");
            entity.read_with(cx, |app, _| {
                assert!(app.settings.imperial_units);
                assert!(!app.settings.telemetry_hud);
            });
            let saved = Settings::load(&config_path);
            assert_eq!(saved.default_playback_speed, 1.0);
            assert_eq!(saved.chart_window_seconds, 2);
            assert!(saved.imperial_units);
            assert!(!saved.telemetry_hud);
        });
    }

    #[test]
    fn settings_capture_and_library_controls_persist() {
        let paths = temp_paths("settings-capture-library");
        let config_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.read_with(cx, |app, _| {
                assert!(app.settings.open_edit_after_capture);
                assert_eq!(app.settings.library_grouping, LibraryGrouping::Event);
            });
            simulate_keys(cx, "shift-a");
            simulate_keys(cx, "shift-g");
            entity.read_with(cx, |app, _| {
                assert!(!app.settings.open_edit_after_capture);
                assert_eq!(app.settings.library_grouping, LibraryGrouping::Track);
            });
            let saved = Settings::load(&config_path);
            assert!(!saved.open_edit_after_capture);
            assert_eq!(saved.library_grouping, LibraryGrouping::Track);
            entity.update(cx, |app, cx| app.cycle_library_grouping(cx));
            assert_eq!(
                Settings::load(&config_path).library_grouping,
                LibraryGrouping::Event
            );
        });
    }

    #[test]
    fn hide_from_dock_toggle_persists_and_applies_activation_policy() {
        let paths = temp_paths("hide-from-dock-toggle");
        let config_path = paths.config_dir.join("settings.json");
        Settings {
            hide_from_dock: true,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&config_path)
        .unwrap();
        let activation = RecordingActivationPolicy::new();
        with_app_platform(paths, activation.clone(), true, |entity, cx| {
            entity.read_with(cx, |app, _| assert!(app.settings.hide_from_dock));
            assert_eq!(activation.calls(), vec![true]);
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field
                        .update(cx, |field, cx| field.set_text("hide from dock", window, cx));
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert!(!app.settings.hide_from_dock);
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Hide from Dock"))
                );
            });
            assert!(!Settings::load(&config_path).hide_from_dock);
            assert_eq!(activation.calls(), vec![true, false]);
        });
    }

    #[test]
    fn hide_from_dock_save_failure_keeps_setting_and_error_notice() {
        let paths = temp_paths("hide-from-dock-save-failure");
        let config_dir = paths.config_dir.clone();
        let config_path = paths.config_dir.join("settings.json");
        let activation = RecordingActivationPolicy::new();
        with_app_platform(paths, activation.clone(), true, |entity, cx| {
            fs::remove_dir_all(&config_dir).unwrap();
            fs::write(&config_dir, b"not a directory").unwrap();
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field
                        .update(cx, |field, cx| field.set_text("hide from dock", window, cx));
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert!(!app.settings.hide_from_dock);
                let notice = app.notice.as_ref().expect("save error notice");
                assert_eq!(notice.kind, NoticeKind::Error);
                assert!(notice.text.contains("Could not save settings"));
                assert!(!notice.text.contains("Hide from Dock"));
            });
            assert!(!Settings::load(&config_path).hide_from_dock);
            assert_eq!(activation.calls(), vec![false]);
        });
    }

    #[test]
    fn hide_from_dock_unavailable_without_platform_support() {
        let paths = temp_paths("hide-from-dock-unavailable");
        let config_path = paths.config_dir.join("settings.json");
        let activation = RecordingActivationPolicy::new();
        with_app_platform(paths, activation.clone(), false, |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert!(!app.hide_from_dock_supported);
                assert!(!app.has_desktop_settings());
                assert!(
                    app.palette_command_unavailable(PaletteCommand::ToggleHideFromDock)
                        .is_some()
                );
            });
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field
                        .update(cx, |field, cx| field.set_text("hide from dock", window, cx));
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                assert!(!app.settings.hide_from_dock);
                assert!(
                    app.notice.as_ref().is_some_and(|notice| {
                        notice.text.to_lowercase().contains("unavailable")
                    })
                );
            });
            assert!(!Settings::load(&config_path).hide_from_dock);
            assert!(activation.calls().is_empty());
        });
    }

    #[test]
    fn settings_event_tags_toggle_persists_and_refreshes_stale_cache() {
        let paths = temp_paths("settings-events-toggle");
        let config_path = paths.config_dir.join("settings.json");
        let cache_dir = paths.cache_dir.clone();
        let transport = FakeTransport::new([fake_ok(r#"{"result":[]}"#)]);
        with_app_transport(paths, transport.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            simulate_keys(cx, "shift-e");
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.settings.event_tags);
                assert!(app.event_cache.last_fetched_at_ms() > 0);
                assert!(
                    app.event_status
                        .as_deref()
                        .is_some_and(|status| status.contains("Updated"))
                );
            });
            assert!(Settings::load(&config_path).event_tags);
            let urls = transport.urls();
            assert_eq!(urls.len(), 1);
            assert!(urls[0].ends_with("/2/active.json"));
            let cache = EventCacheStore::new(&cache_dir).load();
            assert!(cache.polyphony_fetched_at_ms > 0);
        });
    }

    #[test]
    fn settings_refresh_events_manual_forces_both_feeds_while_disabled() {
        let paths = temp_paths("settings-events-manual");
        let cache_dir = paths.cache_dir.clone();
        let transport = FakeTransport::new([
            fake_ok(r#"{"result":[]}"#),
            fake_ok(r#"{"data":[]}"#),
            fake_ok(r#"{"data":[]}"#),
            fake_ok(r#"{"data":[]}"#),
        ]);
        with_app_transport(paths, transport.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.update(cx, |app, cx| {
                app.gridstats_key = Some("key_test".to_owned());
                app.refresh_events_manual(cx);
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(!app.settings.event_tags);
                assert!(app.event_status.as_deref().is_some_and(|status| {
                    status.contains("Updated") && status.contains("GridStats")
                }));
            });
            let requests = transport.requests();
            assert_eq!(requests.len(), 4);
            assert!(requests[0].url.ends_with("/2/active.json"));
            assert_eq!(requests[0].bearer, None);
            assert_eq!(
                requests[1].url,
                "https://gt-gridstats.com/api/dailies/this-week"
            );
            assert_eq!(requests[1].bearer.as_deref(), Some("key_test"));
            let cache = EventCacheStore::new(&cache_dir).load();
            assert!(cache.polyphony_fetched_at_ms > 0);
            assert!(cache.gridstats_fetched_at_ms > 0);
        });
    }

    #[test]
    fn settings_refresh_events_failure_keeps_cache_and_shows_error() {
        let paths = temp_paths("settings-events-failure");
        let cache_dir = paths.cache_dir.clone();
        let cache_store = EventCacheStore::new(&cache_dir);
        let original = EventCacheFile {
            gridstats_fetched_at_ms: 100,
            polyphony_fetched_at_ms: 200,
            polyphony_folder: 2,
            events: Vec::new(),
        };
        cache_store.save(&original).unwrap();
        let transport = FakeTransport::new([Err("offline".to_owned())]);
        with_app_transport(paths, transport, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.update(cx, |app, cx| app.refresh_events_manual(cx));
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(
                    app.event_status
                        .as_deref()
                        .is_some_and(|status| status.contains("offline"))
                );
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("offline"))
                );
            });
            assert_eq!(EventCacheStore::new(&cache_dir).load(), original);
        });
    }

    #[test]
    fn settings_owner_psn_saves_normalized_profile_and_selects_owner() {
        let paths = temp_paths("settings-owner");
        let config_dir = paths.config_dir.clone();
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_owner_field_text("  owner_test  ", window, cx);
                    app.save_owner_psn(window, cx);
                });
            });
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.profile_book.owner_psn.as_deref(), Some("owner_test"));
                let owner = app.profile_book.owner().unwrap();
                assert_eq!(owner.psn_id, "owner_test");
                assert_eq!(owner.nickname, "owner_test");
                assert_eq!(app.owner_field.read(cx).content(), "owner_test");
            });
            let saved = DriverProfileStore::new(&config_dir).load();
            assert_eq!(saved.owner_psn.as_deref(), Some("owner_test"));
            assert!(saved.profile("owner_test").is_some());
        });
    }

    #[test]
    fn settings_refresh_owner_profile_updates_nickname_and_ratings() {
        let paths = temp_paths("settings-owner-refresh");
        let config_dir = paths.config_dir.clone();
        let transport = FakeTransport::new([fake_ok(
            r#"{"drivers":[{"PSN_ID":"driver_test","Nickname":"Alpha","DR":"B","SR":"S","country_code":"jp"}]}"#,
        )]);
        with_app_transport(paths, transport.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.gridstats_key = Some("key_test".to_owned());
                    app.set_owner_field_text("driver_test", window, cx);
                    app.save_owner_psn(window, cx);
                    app.refresh_owner_profile(cx);
                });
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                let owner = app.profile_book.owner().unwrap();
                assert_eq!(owner.nickname, "Alpha");
                assert_eq!(owner.country_code.as_deref(), Some("JP"));
                assert_eq!(owner.dr.as_deref(), Some("B"));
                assert_eq!(owner.sr.as_deref(), Some("S"));
                assert!(
                    app.profile_status
                        .as_deref()
                        .is_some_and(|status| status.contains("driver_test"))
                );
            });
            let requests = transport.requests();
            assert_eq!(requests.len(), 1);
            assert_eq!(
                requests[0].url,
                "https://gt-gridstats.com/api/racers/driver_test"
            );
            assert_eq!(requests[0].bearer.as_deref(), Some("key_test"));
            let saved = DriverProfileStore::new(&config_dir).load();
            assert_eq!(saved.owner().unwrap().nickname, "Alpha");
        });
    }

    #[test]
    fn settings_profile_removal_keeps_lap_driver_and_clears_owner_only_when_owner() {
        let paths = temp_paths("settings-profile-remove");
        let config_dir = paths.config_dir.clone();
        let profile = |psn: &str, nickname: &str| DriverProfile {
            psn_id: psn.to_owned(),
            nickname: nickname.to_owned(),
            country_code: Some("JP".to_owned()),
            dr: Some("B".to_owned()),
            sr: Some("S".to_owned()),
            fetched_at_ms: Some(current_time_ms()),
            not_found: false,
        };
        let mut book = ProfileBook::default();
        book.save(profile("driver_a", "Alpha"));
        book.save(profile("driver_b", "Beta"));
        book.set_owner(profile("driver_a", "Alpha"));
        save_profile_book(&paths, &book);
        save_lap(
            &paths,
            "lap-a",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        save_lap(
            &paths,
            "lap-b",
            "2026-11-21T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        set_lap_driver(&paths, "lap-a", "driver_a");
        set_lap_driver(&paths, "lap-b", "driver_b");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.owner_field.read(cx).content(), "driver_a");
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.remove_profile("driver_b", window, cx));
            });
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.profile_book.owner_psn.as_deref(), Some("driver_a"));
                assert_eq!(app.owner_field.read(cx).content(), "driver_a");
                assert_eq!(
                    app.store.load("lap-a").unwrap().driver_psn_id.as_deref(),
                    Some("driver_a")
                );
                assert_eq!(
                    app.store.load("lap-b").unwrap().driver_psn_id.as_deref(),
                    Some("driver_b")
                );
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.request_remove_profile("driver_a", window, cx)
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::RemoveProfile));
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.profile_book.owner_psn, None);
                assert_eq!(app.owner_field.read(cx).content(), "");
                assert!(app.profile_book.profile("driver_a").is_none());
                assert_eq!(
                    app.store.load("lap-a").unwrap().driver_psn_id.as_deref(),
                    Some("driver_a")
                );
                assert_eq!(
                    app.store.load("lap-b").unwrap().driver_psn_id.as_deref(),
                    Some("driver_b")
                );
            });
            let saved = DriverProfileStore::new(&config_dir).load();
            assert!(saved.profile("driver_a").is_none());
            assert!(saved.profile("driver_b").is_none());
        });
    }

    #[test]
    fn settings_refresh_stale_profiles_fetches_and_updates_count() {
        let paths = temp_paths("settings-profiles-stale");
        let transport = FakeTransport::new([
            fake_ok(
                r#"{"drivers":[{"PSN_ID":"driver_a","Nickname":"Alpha","DR":"B","SR":"S","country_code":"JP"}]}"#,
            ),
            fake_ok(
                r#"{"drivers":[{"PSN_ID":"driver_b","Nickname":"Beta","DR":"C","SR":"B","country_code":"GB"}]}"#,
            ),
        ]);
        save_lap(
            &paths,
            "lap-a",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        save_lap(
            &paths,
            "lap-b",
            "2026-11-21T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        set_lap_driver(&paths, "lap-a", "driver_a");
        set_lap_driver(&paths, "lap-b", "driver_b");
        with_app_transport(paths, transport.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.update(cx, |app, cx| {
                app.gridstats_key = Some("key_test".to_owned());
                assert_eq!(app.stale_profile_count(), 2);
                app.refresh_stale_profiles(cx);
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.stale_profile_count(), 0);
                assert_eq!(
                    app.profile_book.profile("driver_a").unwrap().nickname,
                    "Alpha"
                );
                assert_eq!(
                    app.profile_book.profile("driver_b").unwrap().nickname,
                    "Beta"
                );
            });
            assert_eq!(transport.requests().len(), 2);
        });
    }

    #[test]
    fn settings_event_region_folder_prefers_device_country_then_owner_then_europe() {
        let owner_book = |paths: &AppPaths| {
            let mut book = ProfileBook::default();
            book.set_owner(profile("driver_owner", "Owner"));
            save_profile_book(paths, &book);
        };
        for (device, expected) in [(Some("US"), 6), (None, 4), (Some("ZZ"), 4)] {
            let paths = temp_paths("event-region-fallback");
            owner_book(&paths);
            with_app_services_country(
                paths,
                Arc::new(MemorySecretStore::new()),
                device,
                |entity, cx| {
                    entity.read_with(cx, |app, _| assert_eq!(app.event_region_folder(), expected));
                },
            );
        }
        let paths = temp_paths("event-region-default");
        with_app(paths, |entity, cx| {
            entity.read_with(cx, |app, _| assert_eq!(app.event_region_folder(), 2));
        });
    }

    #[test]
    fn settings_event_tags_startup_refreshes_stale_cache() {
        let paths = temp_paths("events-startup");
        Settings {
            event_tags: true,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let transport = FakeTransport::new([fake_ok(r#"{"result":[]}"#)]);
        with_app_transport(paths, transport.clone(), |entity, cx| {
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.event_cache.polyphony_fetched_at_ms > 0);
                assert!(
                    app.event_status
                        .as_deref()
                        .is_some_and(|status| status.contains("Updated"))
                );
            });
            let urls = transport.urls();
            assert_eq!(urls.len(), 1);
            assert!(urls[0].ends_with("/2/active.json"));
        });
    }

    #[test]
    fn settings_library_entry_refreshes_stale_event_cache() {
        let paths = temp_paths("events-library-entry");
        Settings {
            event_tags: true,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let now = current_time_ms();
        EventCacheStore::new(&paths.cache_dir)
            .save(&EventCacheFile {
                gridstats_fetched_at_ms: now,
                polyphony_fetched_at_ms: now,
                polyphony_folder: 2,
                events: Vec::new(),
            })
            .unwrap();
        let transport = FakeTransport::new([fake_ok(r#"{"result":[]}"#)]);
        with_app_transport(paths.clone(), transport.clone(), |entity, cx| {
            drive_app(&entity, cx);
            assert!(transport.urls().is_empty());
            EventCacheStore::new(&paths.cache_dir)
                .save(&EventCacheFile {
                    gridstats_fetched_at_ms: 0,
                    polyphony_fetched_at_ms: 0,
                    polyphony_folder: 2,
                    events: Vec::new(),
                })
                .unwrap();
            simulate_keys(cx, "secondary-4");
            simulate_keys(cx, "secondary-1");
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.event_cache.polyphony_fetched_at_ms > 0);
            });
            let urls = transport.urls();
            assert_eq!(urls.len(), 1);
            assert!(urls[0].ends_with("/2/active.json"));
        });
    }

    #[test]
    fn settings_secret_load_retries_stale_gridstats_refresh() {
        let paths = temp_paths("events-secret-retry");
        Settings {
            event_tags: true,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let secrets = Arc::new(SlowSecretStore {
            started: Mutex::new(Some(started_tx)),
            gate: gate.clone(),
            value: "stored_key".to_owned(),
            deleted: Arc::new(Mutex::new(false)),
        });
        let transport = FakeTransport::new([
            fake_ok(r#"{"result":[]}"#),
            fake_ok(r#"{"data":[]}"#),
            fake_ok(r#"{"data":[]}"#),
            fake_ok(r#"{"data":[]}"#),
        ]);
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_services_and_country(
                paths,
                secrets,
                transport.clone(),
                None,
                window,
                cx,
            )
        });
        started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("secret load starts");
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.tick(window, cx));
            });
            let startup_done = entity.read_with(cx, |app, _| {
                app.event_refresh_task.is_none()
                    && app.event_cache_store.load().polyphony_fetched_at_ms > 0
            });
            if startup_done {
                break;
            }
            assert!(Instant::now() < deadline, "startup refresh did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(transport.urls().len(), 1);
        {
            let (lock, condvar) = &*gate;
            *lock.lock().unwrap() = true;
            condvar.notify_all();
        }
        drive_app(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert_eq!(app.gridstats_key.as_deref(), Some("stored_key"));
            assert!(app.event_cache.gridstats_fetched_at_ms > 0);
        });
        let urls = transport.urls();
        assert_eq!(urls.len(), 4);
        assert!(urls[0].ends_with("/2/active.json"));
        assert_eq!(urls[1], "https://gt-gridstats.com/api/dailies/this-week");
        assert_eq!(urls[2], "https://gt-gridstats.com/api/dailies/next-week");
        assert_eq!(urls[3], "https://gt-gridstats.com/api/tt-live");
    }

    #[test]
    fn settings_secret_arriving_during_refresh_retries_gridstats() {
        let paths = temp_paths("events-secret-race");
        Settings {
            event_tags: true,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let (secret_started_tx, secret_started_rx) = std::sync::mpsc::channel();
        let secret_gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let secrets = Arc::new(SlowSecretStore {
            started: Mutex::new(Some(secret_started_tx)),
            gate: secret_gate.clone(),
            value: "stored_key".to_owned(),
            deleted: Arc::new(Mutex::new(false)),
        });
        let (transport_started_tx, transport_started_rx) = std::sync::mpsc::channel();
        let transport_gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let transport = Arc::new(BlockingTransport::new(
            FakeTransport::new([
                fake_ok(r#"{"result":[]}"#),
                fake_ok(r#"{"data":[]}"#),
                fake_ok(r#"{"data":[]}"#),
                fake_ok(r#"{"data":[]}"#),
            ]),
            transport_started_tx,
            transport_gate.clone(),
        ));
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_services_and_country(
                paths,
                secrets,
                transport.clone(),
                None,
                window,
                cx,
            )
        });
        secret_started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("secret load starts");
        transport_started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("cdn refresh starts");
        {
            let (lock, condvar) = &*secret_gate;
            *lock.lock().unwrap() = true;
            condvar.notify_all();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.tick(window, cx));
            });
            let secret_done = entity.read_with(cx, |app, _| {
                app.secret_task.is_none() && app.gridstats_key.is_some()
            });
            if secret_done {
                break;
            }
            assert!(Instant::now() < deadline, "secret load did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        {
            let (lock, condvar) = &*transport_gate;
            *lock.lock().unwrap() = true;
            condvar.notify_all();
        }
        drive_app(&entity, cx);
        entity.read_with(cx, |app, _| {
            assert!(app.event_cache.gridstats_fetched_at_ms > 0);
        });
        assert_eq!(transport.urls().len(), 4);
    }

    struct ToggledSecretStore {
        value: Mutex<Option<String>>,
        fail_writes: Mutex<bool>,
    }

    impl ToggledSecretStore {
        fn new(value: Option<&str>, fail_writes: bool) -> Self {
            Self {
                value: Mutex::new(value.map(str::to_owned)),
                fail_writes: Mutex::new(fail_writes),
            }
        }

        fn stored(&self) -> Option<String> {
            self.value.lock().unwrap().clone()
        }

        fn set_failing(&self, fail_writes: bool) {
            *self.fail_writes.lock().unwrap() = fail_writes;
        }
    }

    impl SecretStore for ToggledSecretStore {
        fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
            Ok(self.stored())
        }

        fn set(&self, _key: &str, value: &str) -> Result<(), SecretError> {
            if *self.fail_writes.lock().unwrap() {
                return Err(SecretError::Unavailable("writes unavailable".to_owned()));
            }
            *self.value.lock().unwrap() = Some(value.to_owned());
            Ok(())
        }

        fn delete(&self, _key: &str) -> Result<(), SecretError> {
            if *self.fail_writes.lock().unwrap() {
                return Err(SecretError::Unavailable("writes unavailable".to_owned()));
            }
            *self.value.lock().unwrap() = None;
            Ok(())
        }
    }

    struct UnavailableSecretStore {
        deletes: AtomicU32,
    }

    impl UnavailableSecretStore {
        fn new() -> Self {
            Self {
                deletes: AtomicU32::new(0),
            }
        }
    }

    impl SecretStore for UnavailableSecretStore {
        fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
            Err(SecretError::Unavailable("store offline".to_owned()))
        }

        fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
            Err(SecretError::Unavailable("store offline".to_owned()))
        }

        fn delete(&self, _key: &str) -> Result<(), SecretError> {
            self.deletes.fetch_add(1, Ordering::SeqCst);
            Err(SecretError::Unavailable("store offline".to_owned()))
        }
    }

    struct SlowSecretStore {
        started: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        gate: Arc<(Mutex<bool>, std::sync::Condvar)>,
        value: String,
        deleted: Arc<Mutex<bool>>,
    }

    impl SecretStore for SlowSecretStore {
        fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
            if key != GRIDSTATS_API_KEY {
                return Ok(None);
            }
            if let Some(sender) = self.started.lock().unwrap().take() {
                let _ = sender.send(());
            }
            let (lock, condvar) = &*self.gate;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
            Ok(Some(self.value.clone()))
        }

        fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
            Ok(())
        }

        fn delete(&self, _key: &str) -> Result<(), SecretError> {
            *self.deleted.lock().unwrap() = true;
            Ok(())
        }
    }

    #[test]
    fn settings_secret_key_loads_from_store_off_ui_thread_and_starts_hidden() {
        let paths = temp_paths("settings-secret-load");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let secrets = Arc::new(SlowSecretStore {
            started: Mutex::new(Some(started_tx)),
            gate: gate.clone(),
            value: "stored_key".to_owned(),
            deleted: Arc::new(Mutex::new(false)),
        });
        let services = Arc::new(AppServices::new(
            paths,
            secrets,
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) =
            app.add_window_view(|window, cx| AppState::new_with_services(services, window, cx));
        started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("secret load starts");
        entity.read_with(cx, |app, cx| {
            assert_eq!(app.gridstats_key, None);
            assert_eq!(app.gridstats_field.read(cx).content(), "");
        });
        {
            let (lock, condvar) = &*gate;
            *lock.lock().unwrap() = true;
            condvar.notify_all();
        }
        drive_app(&entity, cx);
        entity.read_with(cx, |app, cx| {
            assert_eq!(app.gridstats_key.as_deref(), Some("stored_key"));
            assert_eq!(app.gridstats_field.read(cx).content(), "");
        });
    }

    #[test]
    fn settings_clear_during_startup_load_does_not_restore_the_key() {
        let paths = temp_paths("settings-secret-load-clear");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let deleted = Arc::new(Mutex::new(false));
        let secrets = Arc::new(SlowSecretStore {
            started: Mutex::new(Some(started_tx)),
            gate: gate.clone(),
            value: "stored_key".to_owned(),
            deleted: deleted.clone(),
        });
        let services = Arc::new(AppServices::new(
            paths,
            secrets,
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) =
            app.add_window_view(|window, cx| AppState::new_with_services(services, window, cx));
        started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("secret load starts");
        entity.read_with(cx, |app, _| {
            assert_eq!(app.secret_generation, 0);
        });
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
        });
        entity.read_with(cx, |app, cx| {
            assert_eq!(app.secret_generation, 1);
            assert_eq!(app.gridstats_key, None);
            assert_eq!(app.gridstats_field.read(cx).content(), "");
        });
        {
            let (lock, condvar) = &*gate;
            *lock.lock().unwrap() = true;
            condvar.notify_all();
        }
        drive_app(&entity, cx);
        entity.read_with(cx, |app, cx| {
            assert_eq!(app.gridstats_key, None);
            assert_eq!(app.gridstats_field.read(cx).content(), "");
            assert_eq!(app.key_status.as_deref(), Some("Cleared"));
        });
        assert!(*deleted.lock().unwrap());
    }

    #[test]
    fn settings_secret_key_saves_clears_and_field_clears() {
        let paths = temp_paths("settings-secret");
        let secrets = Arc::new(MemorySecretStore::new());
        let config_path = paths.config_dir.join("settings.json");
        let profiles_path = paths.config_dir.join("driver-profiles.json");
        with_app_services(paths, secrets.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.toggle_units(cx);
                    app.set_owner_field_text("driver_test", window, cx);
                    app.save_owner_psn(window, cx);
                    app.set_gridstats_field_text("  key_test  ", window, cx);
                    app.save_gridstats_key(window, cx);
                });
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.gridstats_key.as_deref(), Some("key_test"));
                assert_eq!(app.gridstats_field.read(cx).content(), "");
            });
            assert_eq!(
                secrets.get(GRIDSTATS_API_KEY).unwrap().as_deref(),
                Some("key_test")
            );
            let settings_text = fs::read_to_string(&config_path).unwrap();
            let profiles_text = fs::read_to_string(&profiles_path).unwrap();
            assert!(!settings_text.contains("key_test"));
            assert!(!profiles_text.contains("key_test"));

            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.gridstats_key, None);
                assert_eq!(app.gridstats_field.read(cx).content(), "");
            });
            assert_eq!(secrets.get(GRIDSTATS_API_KEY).unwrap(), None);
        });
    }

    #[test]
    fn settings_failing_secret_store_keeps_key_in_memory_and_reports_session_only() {
        let paths = temp_paths("settings-secret-failing");
        let secrets = Arc::new(MemorySecretStore::failing());
        let config_path = paths.config_dir.join("settings.json");
        let profiles_path = paths.config_dir.join("driver-profiles.json");
        let transport = FakeTransport::new([fake_ok(
            r#"{"drivers":[{"PSN_ID":"driver_test","Nickname":"Session Driver","DR":"A","SR":"S","country_code":"JP"}]}"#,
        )]);
        with_app_services(paths, secrets.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_test_transport(transport.clone());
                    app.toggle_units(cx);
                    app.set_owner_field_text("driver_test", window, cx);
                    app.save_owner_psn(window, cx);
                    app.set_gridstats_field_text("super_secret_key", window, cx);
                    app.save_gridstats_key(window, cx);
                });
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.gridstats_key.as_deref(), Some("super_secret_key"));
                assert!(!app.key_storage_available);
                assert_eq!(
                    app.notice.as_ref().unwrap().text,
                    "Saved for this session. System credential storage is unavailable."
                );
                assert_eq!(
                    app.key_status.as_deref(),
                    Some("Saved for this session. System credential storage is unavailable.")
                );
                assert_eq!(app.gridstats_field.read(cx).content(), "");
            });
            assert_eq!(secrets.get(GRIDSTATS_API_KEY).unwrap(), None);
            assert!(
                !fs::read_to_string(&config_path)
                    .unwrap()
                    .contains("super_secret_key")
            );
            assert!(
                !fs::read_to_string(&profiles_path)
                    .unwrap()
                    .contains("super_secret_key")
            );
            entity.update(cx, |app, cx| app.refresh_owner_profile(cx));
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.profile_book.owner().unwrap().nickname, "Session Driver");
            });
            let requests = transport.requests();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].bearer.as_deref(), Some("super_secret_key"));
        });
    }

    #[test]
    fn settings_clear_after_failed_delete_keeps_tracking_persisted_key() {
        let paths = temp_paths("settings-secret-failed-delete");
        let secrets = Arc::new(ToggledSecretStore::new(Some("stored_key"), true));
        with_app_services(paths, secrets.clone(), |entity, cx| {
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key.as_deref(), Some("stored_key"));
                assert!(app.credential_store_may_hold_key);
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key, None);
                assert!(app.credential_store_may_hold_key);
                assert!(!app.key_storage_available);
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Could not clear"))
                );
                assert!(
                    app.key_status
                        .as_deref()
                        .is_some_and(|status| status.contains("Could not clear"))
                );
            });
            assert_eq!(secrets.stored().as_deref(), Some("stored_key"));
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.credential_store_may_hold_key);
                assert_ne!(app.key_status.as_deref(), Some("Cleared"));
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Could not clear"))
                );
            });
            assert_eq!(secrets.stored().as_deref(), Some("stored_key"));
            secrets.set_failing(false);
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key, None);
                assert!(!app.credential_store_may_hold_key);
                assert_eq!(app.key_status.as_deref(), Some("Cleared"));
                assert_eq!(
                    app.notice.as_ref().unwrap().text,
                    "GridStats API key cleared"
                );
            });
            assert_eq!(secrets.stored(), None);
        });
    }

    #[test]
    fn settings_clear_after_failed_overwrite_of_persisted_key_deletes_old_key() {
        let paths = temp_paths("settings-secret-failed-overwrite");
        let secrets = Arc::new(ToggledSecretStore::new(Some("old_key"), true));
        with_app_services(paths, secrets.clone(), |entity, cx| {
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key.as_deref(), Some("old_key"));
                assert!(app.credential_store_may_hold_key);
            });
            simulate_keys(cx, "secondary-4");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_gridstats_field_text("new_key", window, cx);
                    app.save_gridstats_key(window, cx);
                });
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key.as_deref(), Some("new_key"));
                assert!(app.credential_store_may_hold_key);
                assert!(app.gridstats_key_session_only);
                assert!(!app.key_storage_available);
            });
            assert_eq!(secrets.stored().as_deref(), Some("old_key"));
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key, None);
                assert!(app.credential_store_may_hold_key);
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Could not clear"))
                );
            });
            assert_eq!(secrets.stored().as_deref(), Some("old_key"));
            secrets.set_failing(false);
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key, None);
                assert!(!app.credential_store_may_hold_key);
                assert!(!app.gridstats_key_session_only);
                assert_eq!(app.key_status.as_deref(), Some("Cleared"));
                assert_eq!(
                    app.notice.as_ref().unwrap().text,
                    "GridStats API key cleared"
                );
            });
            assert_eq!(secrets.stored(), None);
        });
    }

    #[test]
    fn settings_clear_session_only_key_skips_store_delete_and_reports_cleared() {
        let paths = temp_paths("settings-secret-session-clear");
        let secrets = Arc::new(MemorySecretStore::failing());
        with_app_services(paths, secrets.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_gridstats_field_text("session_only_key", window, cx);
                    app.save_gridstats_key(window, cx);
                });
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.gridstats_key_session_only);
                assert!(!app.key_storage_available);
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.gridstats_key, None);
                assert!(!app.gridstats_key_session_only);
                assert_eq!(app.key_status.as_deref(), Some("Cleared"));
                let notice = app.notice.as_ref().unwrap();
                assert_eq!(notice.text, "GridStats API key cleared");
                assert!(matches!(notice.kind, NoticeKind::Info));
                assert_eq!(app.gridstats_field.read(cx).content(), "");
            });
            assert_eq!(secrets.get(GRIDSTATS_API_KEY).unwrap(), None);
        });
    }

    #[test]
    fn settings_session_only_clear_after_unavailable_load_reports_cleared() {
        let paths = temp_paths("settings-secret-unavailable-load");
        let secrets = Arc::new(UnavailableSecretStore::new());
        with_app_services(paths, secrets.clone(), |entity, cx| {
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(!app.key_storage_available);
                assert!(!app.credential_store_may_hold_key);
            });
            simulate_keys(cx, "secondary-4");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_gridstats_field_text("session_key", window, cx);
                    app.save_gridstats_key(window, cx);
                });
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.gridstats_key.as_deref(), Some("session_key"));
                assert!(app.gridstats_key_session_only);
                assert!(!app.credential_store_may_hold_key);
                assert!(!app.key_storage_available);
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.clear_gridstats_key(window, cx));
            });
            drive_app(&entity, cx);
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.gridstats_key, None);
                assert!(!app.gridstats_key_session_only);
                assert!(!app.credential_store_may_hold_key);
                assert_eq!(app.key_status.as_deref(), Some("Cleared"));
                let notice = app.notice.as_ref().unwrap();
                assert_eq!(notice.text, "GridStats API key cleared");
                assert!(matches!(notice.kind, NoticeKind::Info));
                assert_eq!(app.gridstats_field.read(cx).content(), "");
            });
            assert_eq!(secrets.deletes.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn stale_saved_outcome_does_not_overwrite_current_key_status() {
        let paths = temp_paths("settings-secret-stale-save");
        with_app(paths, |entity, cx| {
            entity.update(cx, |app, cx| {
                app.gridstats_key = None;
                app.secret_pending_saves = 1;
                app.credential_store_may_hold_key = false;
                app.gridstats_key_session_only = false;
                app.key_storage_available = false;
                app.key_status = Some("Cleared".to_owned());
                app.handle_secret_outcome(
                    SecretOutcome::Saved {
                        value: "stale_key".to_owned(),
                        prior_store_may_hold_key: false,
                        result: Ok(()),
                    },
                    cx,
                );
                assert_eq!(app.secret_pending_saves, 0);
                assert!(app.credential_store_may_hold_key);
                assert_eq!(app.key_status.as_deref(), Some("Cleared"));
                assert!(!app.key_storage_available);
                assert!(!app.gridstats_key_session_only);
            });
            entity.update(cx, |app, cx| {
                app.gridstats_key = Some("current_key".to_owned());
                app.secret_pending_saves = 1;
                app.credential_store_may_hold_key = true;
                app.gridstats_key_session_only = true;
                app.key_storage_available = false;
                app.key_status = Some("Waiting for save".to_owned());
                app.handle_secret_outcome(
                    SecretOutcome::Saved {
                        value: "stale_key".to_owned(),
                        prior_store_may_hold_key: true,
                        result: Ok(()),
                    },
                    cx,
                );
                assert_eq!(app.secret_pending_saves, 0);
                assert!(app.credential_store_may_hold_key);
                assert_eq!(app.key_status.as_deref(), Some("Waiting for save"));
                assert!(!app.key_storage_available);
                assert!(app.gridstats_key_session_only);
            });
        });
    }

    #[test]
    fn settings_saved_profile_keyboard_commands_select_refresh_and_remove() {
        let paths = temp_paths("settings-saved-profile-keys");
        let profile = |psn: &str, nickname: &str| DriverProfile {
            psn_id: psn.to_owned(),
            nickname: nickname.to_owned(),
            country_code: Some("JP".to_owned()),
            dr: Some("B".to_owned()),
            sr: Some("S".to_owned()),
            fetched_at_ms: Some(current_time_ms()),
            not_found: false,
        };
        let mut book = ProfileBook::default();
        book.save(profile("driver_a", "Alpha"));
        book.save(profile("driver_b", "Beta"));
        book.set_owner(profile("driver_a", "Alpha"));
        save_profile_book(&paths, &book);
        let transport = FakeTransport::new([fake_ok(
            r#"{"drivers":[{"PSN_ID":"driver_b","Nickname":"Beta Updated","DR":"A","SR":"S","country_code":"GB"}]}"#,
        )]);
        with_app_transport(paths, transport.clone(), |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.update(cx, |app, _| {
                app.gridstats_key = Some("key_test".to_owned());
            });
            entity.read_with(cx, |app, _| assert_eq!(app.profile_selected, 0));
            simulate_keys(cx, "shift-s");
            entity.read_with(cx, |app, _| assert_eq!(app.profile_selected, 1));
            simulate_keys(cx, "shift-z");
            entity.read_with(cx, |app, _| assert_eq!(app.profile_selected, 0));
            simulate_keys(cx, "shift-s");
            simulate_keys(cx, "shift-y");
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(
                    app.profile_book.profile("driver_b").unwrap().nickname,
                    "Beta Updated"
                );
            });
            let requests = transport.requests();
            assert_eq!(requests.len(), 1);
            assert_eq!(
                requests[0].url,
                "https://gt-gridstats.com/api/racers/driver_b"
            );
            simulate_keys(cx, "shift-m");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::RemoveProfile));
                assert_eq!(app.pending_remove_psn.as_deref(), Some("driver_b"));
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, cx| {
                assert!(app.overlay.is_none());
                assert!(app.profile_book.profile("driver_b").is_none());
                assert!(app.profile_book.profile("driver_a").is_some());
                assert_eq!(app.profile_book.owner_psn.as_deref(), Some("driver_a"));
                assert_eq!(app.owner_field.read(cx).content(), "driver_a");
            });
        });
    }

    #[cfg(unix)]
    fn expected_local_offset_seconds(ms: i64) -> i32 {
        let timestamp = ms.div_euclid(1_000) as libc::time_t;
        let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
        let pointer = unsafe { libc::localtime_r(&timestamp, tm.as_mut_ptr()) };
        if pointer.is_null() {
            return 0;
        }
        let tm = unsafe { tm.assume_init() };
        i32::try_from(tm.tm_gmtoff).unwrap_or(0)
    }

    #[cfg(not(unix))]
    fn expected_local_offset_seconds(_ms: i64) -> i32 {
        0
    }

    #[test]
    fn settings_local_offset_labels_use_local_offset_with_utc_fallback() {
        let timestamp = 1_704_151_800_000;
        let expected_offset = expected_local_offset_seconds(timestamp);
        assert_eq!(local_offset_seconds_at(timestamp), expected_offset);
        assert_eq!(
            local_offset_seconds(),
            expected_local_offset_seconds(current_time_ms())
        );
        assert_eq!(
            format_event_timestamp_with_offset(timestamp, 0),
            "2024-01-01 23:30"
        );
        assert_eq!(
            format_event_timestamp_with_offset(timestamp, 3_600),
            "2024-01-02 00:30"
        );
        assert_eq!(
            format_event_timestamp_with_offset(timestamp, -18_000),
            "2024-01-01 18:30"
        );
        assert_eq!(
            format_event_timestamp(timestamp),
            format_event_timestamp_with_offset(timestamp, expected_offset)
        );
        assert_eq!(format_event_timestamp(0), "Never");
        let profile = DriverProfile {
            psn_id: "driver_test".to_owned(),
            nickname: "Driver".to_owned(),
            country_code: Some("JP".to_owned()),
            dr: Some("B".to_owned()),
            sr: Some("S".to_owned()),
            fetched_at_ms: Some(timestamp),
            not_found: false,
        };
        let now_ms = timestamp + 25 * 3_600_000;
        assert!(
            rating_with_age_label(&profile, now_ms, 0)
                .unwrap()
                .contains("Jan 1")
        );
        assert!(
            rating_with_age_label(&profile, now_ms, 3_600)
                .unwrap()
                .contains("Jan 2")
        );
        assert_eq!(
            profile_rating_label(&profile, now_ms),
            rating_with_age_label(&profile, now_ms, expected_offset)
        );
    }

    #[test]
    fn settings_about_unlocks_developer_tools_opens_flows_urls_and_diagnostics() {
        let paths = temp_paths("settings-about");
        let config_path = paths.config_dir.join("settings.json");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            entity.update(cx, |app, cx| {
                for _ in 0..7 {
                    app.tap_version(cx);
                }
            });
            entity.read_with(cx, |app, _| {
                assert!(app.settings.developer_tools);
            });
            simulate_keys(cx, "shift-j");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.settings.analytics_internal, Some(true));
            });
            assert_eq!(Settings::load(&config_path).analytics_internal, Some(true));
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_import_from_settings(window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
            });
            simulate_keys(cx, "escape");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_export_from_settings(window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::ExportArchive));
            });
            simulate_keys(cx, "escape");
            entity.update(cx, |app, cx| {
                app.open_data_source(GRIDSTATS_URL, cx);
            });
            assert_eq!(cx.opened_url().as_deref(), Some(GRIDSTATS_URL));
            entity.update(cx, |app, cx| {
                app.open_data_source(GRAN_TURISMO_URL, cx);
            });
            assert_eq!(cx.opened_url().as_deref(), Some(GRAN_TURISMO_URL));
            entity.update(cx, |app, cx| app.copy_diagnostics(cx));
            let clipboard = cx.update(|_, cx| {
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default()
            });
            assert!(clipboard.contains("LapCraft diagnostics"));
            assert!(clipboard.contains("Version: 0.1.0"));
        });
    }

    #[test]
    fn settings_data_source_palette_and_shortcuts_open_urls() {
        let paths = temp_paths("settings-data-sources");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            simulate_keys(cx, "shift-l");
            assert_eq!(cx.opened_url().as_deref(), Some(GRIDSTATS_URL));
            simulate_keys(cx, "shift-t");
            assert_eq!(cx.opened_url().as_deref(), Some(GRAN_TURISMO_URL));
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("open gt gridstats", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            assert_eq!(cx.opened_url().as_deref(), Some(GRIDSTATS_URL));
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("open gran turismo 7", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            assert_eq!(cx.opened_url().as_deref(), Some(GRAN_TURISMO_URL));
        });
    }

    #[test]
    fn settings_keyboard_typing_in_fields_does_not_fire_settings_or_navigation_shortcuts() {
        let paths = temp_paths("settings-keyboard");
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "secondary-4");
            let owner_focus =
                entity.read_with(cx, |app, cx| app.owner_field.read(cx).focus_handle());
            cx.update(|window, cx| window.focus(&owner_focus, cx));
            simulate_keys(
                cx,
                "e r p o f k c u v w a g d i x j s b h n z shift-e shift-r shift-p shift-o shift-f shift-k shift-c shift-u shift-v shift-w shift-a shift-g shift-d shift-i shift-x shift-j shift-l shift-t",
            );
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Settings);
                assert!(app.overlay.is_none());
                assert!(!app.settings.event_tags);
                assert!(app.settings.open_edit_after_capture);
                assert_eq!(app.settings.library_grouping, LibraryGrouping::Event);
                assert_eq!(app.settings.default_playback_speed, 1.0);
                assert_eq!(app.settings.chart_window_seconds, 5);
                assert!(!app.settings.imperial_units);
                assert!(app.settings.telemetry_hud);
                assert!(!app.settings.developer_tools);
            });
            assert_eq!(cx.opened_url(), None);
            let key_focus =
                entity.read_with(cx, |app, cx| app.gridstats_field.read(cx).focus_handle());
            cx.update(|window, cx| window.focus(&key_focus, cx));
            simulate_keys(
                cx,
                "e r p o f k c u v w a g d i x j s b h n z shift-e shift-r shift-p shift-o shift-f shift-k shift-c shift-u shift-v shift-w shift-a shift-g shift-d shift-i shift-x shift-j shift-l shift-t",
            );
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Settings);
                assert!(app.overlay.is_none());
                assert!(!app.settings.event_tags);
                assert!(app.settings.open_edit_after_capture);
                assert_eq!(app.settings.library_grouping, LibraryGrouping::Event);
                assert_eq!(app.settings.default_playback_speed, 1.0);
                assert_eq!(app.settings.chart_window_seconds, 5);
                assert!(!app.settings.imperial_units);
                assert!(app.settings.telemetry_hud);
                assert!(!app.settings.developer_tools);
            });
            assert_eq!(cx.opened_url(), None);
        });
    }

    #[test]
    fn integration_player_speed_and_chart_window_follow_settings() {
        let paths = temp_paths("integration-player-speed-chart");
        let samples = (0..=40)
            .map(|index| sample_at(index * 500, 10.0 + index as f32))
            .collect::<Vec<_>>();
        for (id, captured_at) in [
            ("lap-1", "2026-11-22T10:00:00Z"),
            ("lap-2", "2026-11-21T10:00:00Z"),
        ] {
            save_lap(
                &paths,
                id,
                captured_at,
                20_000,
                "Suzuka Circuit",
                samples.clone(),
            );
        }
        Settings {
            default_playback_speed: 1.5,
            chart_window_seconds: 5,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        with_app(paths, |entity, cx| {
            entity.update(cx, |app, cx| app.open_lap("lap-1", cx));
            entity.update(cx, |app, cx| app.seek_player(10_000, cx));
            entity.read_with(cx, |app, _| {
                let player = app.player.as_ref().expect("player should open");
                assert_eq!(player.clock.speed, 1.5);
                assert_eq!(player.telemetry_ms(), 10_000);
                let wide = chart_window_series(
                    &player.visuals.speed,
                    player.telemetry_ms(),
                    player.duration_ms,
                    5,
                );
                assert_eq!(wide.len(), 21);
            });
            entity.update(cx, |app, cx| app.set_chart_window(2, cx));
            entity.read_with(cx, |app, _| {
                let player = app.player.as_ref().unwrap();
                let narrow = chart_window_series(
                    &player.visuals.speed,
                    player.telemetry_ms(),
                    player.duration_ms,
                    app.settings.chart_window_seconds,
                );
                assert_eq!(narrow.len(), 9);
                assert!((narrow.first().unwrap().0 - 0.0).abs() < 0.001);
                assert!((narrow.last().unwrap().0 - 1.0).abs() < 0.001);
            });
            entity.update(cx, |app, cx| app.open_compare("lap-1", "lap-2", cx));
            entity.read_with(cx, |app, _| {
                let compare = app.compare.as_ref().expect("compare should open");
                assert_eq!(compare.primary.clock.speed, 1.5);
            });
        });
    }

    #[test]
    fn integration_capture_uses_owner_psn_and_keeps_existing_laps() {
        let paths = temp_paths("integration-capture-owner");
        save_lap(
            &paths,
            "lap-existing",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        set_lap_driver(&paths, "lap-existing", "owner_test");
        let mut book = ProfileBook::default();
        book.set_owner(profile("owner_test", "Owner One"));
        save_profile_book(&paths, &book);
        Settings {
            ps5_ip: "127.0.0.1".to_owned(),
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        with_app(paths.clone(), |entity, cx| {
            let first = entity.update(cx, |app, cx| {
                let mut captured = None;
                app.toggle_connection_with(
                    |config| {
                        captured = Some(config);
                        Err("injected capture stop".to_owned())
                    },
                    cx,
                );
                captured.expect("capture config should be built")
            });
            assert_eq!(first.driver_psn_id.as_deref(), Some("owner_test"));
            let boundary = lapcraft_domain::lap::LapBoundary::new(1, 0, 1_000_000_000, 1000);
            let samples = vec![sample_at(0, 10.0), sample_at(1000, 20.0)];
            let first_record = lapcraft_app::capture_save_lap(
                &first,
                "lap-captured-first",
                "2026-11-22T11:00:00Z",
                &boundary,
                &samples,
            )
            .unwrap();
            assert_eq!(first_record.driver_psn_id.as_deref(), Some("owner_test"));

            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_owner_field_text("other_test", window, cx);
                    app.save_owner_psn(window, cx);
                });
            });
            let second = entity.update(cx, |app, cx| {
                let mut captured = None;
                app.toggle_connection_with(
                    |config| {
                        captured = Some(config);
                        Err("injected capture stop".to_owned())
                    },
                    cx,
                );
                captured.expect("capture config should be built")
            });
            assert_eq!(second.driver_psn_id.as_deref(), Some("other_test"));
            let second_record = lapcraft_app::capture_save_lap(
                &second,
                "lap-captured-second",
                "2026-11-22T12:00:00Z",
                &boundary,
                &samples,
            )
            .unwrap();
            assert_eq!(second_record.driver_psn_id.as_deref(), Some("other_test"));

            entity.read_with(cx, |app, _| {
                assert_eq!(
                    app.store
                        .load("lap-existing")
                        .unwrap()
                        .driver_psn_id
                        .as_deref(),
                    Some("owner_test")
                );
                assert_eq!(
                    app.store
                        .load("lap-captured-first")
                        .unwrap()
                        .driver_psn_id
                        .as_deref(),
                    Some("owner_test")
                );
                assert_eq!(app.profile_book.owner().unwrap().psn_id, "other_test");
            });
        });
    }

    #[test]
    fn new_window_shortcut_uses_shared_services_and_focuses_existing_window() {
        let paths = temp_paths("new-window-shortcut");
        let runtime = Arc::new(CaptureRuntime::new());
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            runtime.clone(),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) = app.add_window_view(|window, cx| {
            AppState::new_with_services(services.clone(), window, cx)
        });
        let window_runtime = entity.read_with(cx, |app, _| app.capture_runtime());
        assert!(Arc::ptr_eq(&window_runtime, &runtime));
        simulate_keys(cx, "secondary-n");
        assert_eq!(services.try_recv_command(), Some(ShellCommand::FocusWindow));
    }

    #[test]
    fn capture_runtime_drains_queued_lap_saved_event_after_new_window_attaches() {
        let paths = temp_paths("queued-capture-event");
        save_lap(
            &paths,
            "lap-queued",
            "2026-11-22T10:00:00Z",
            90_000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(90_000, 20.0)],
        );
        Settings {
            ps5_ip: "127.0.0.1".to_owned(),
            open_edit_after_capture: false,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let runtime = Arc::new(CaptureRuntime::new());
        let (sender, receiver) = std::sync::mpsc::channel();
        let config = CaptureConfig::new(
            "127.0.0.1".parse().unwrap(),
            &paths.data_dir,
            Arc::new(Catalog::new()),
        );
        runtime
            .start_with(config, |_| Ok(CaptureHandle::detached(receiver)))
            .unwrap();
        sender
            .send(CaptureEvent::LapSaved {
                lap_id: "lap-queued".to_owned(),
                lap_time_ms: 90_000,
            })
            .unwrap();
        drop(sender);
        with_app_runtime(paths, runtime.clone(), |entity, cx| {
            assert!(runtime.is_running());
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.capture.poll_events().is_empty());
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Lap saved"))
                );
                assert_eq!(app.overlay, None);
            });
            drive_app(&entity, cx);
        });
    }

    #[test]
    fn integration_capture_saved_auto_tags_and_opens_edit() {
        let paths = temp_paths("integration-capture-autotag");
        let captured_at = "2026-11-22T10:00:00Z";
        let captured_ms = parse_rfc3339_ms(captured_at).unwrap();
        save_event_cache(
            &paths,
            vec![cached_event(
                "daily-suzuka",
                EventKind::Daily,
                "Daily Race A",
                captured_ms - 3_600_000,
                captured_ms + 3_600_000,
                Some("Suzuka Circuit"),
            )],
        );
        save_lap(
            &paths,
            "lap-1",
            captured_at,
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        Settings {
            event_tags: true,
            open_edit_after_capture: true,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let transport = FakeTransport::new([]);
        with_app_transport(paths.clone(), transport.clone(), |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_capture_event(
                        CaptureEvent::LapSaved {
                            lap_id: "lap-1".to_owned(),
                            lap_time_ms: 1000,
                        },
                        window,
                        cx,
                    );
                });
            });
            entity.read_with(cx, |app, cx| {
                let tag = app.store.load("lap-1").unwrap().event.unwrap();
                assert_eq!(tag.id, "daily-suzuka");
                assert_eq!(tag.kind, EventKind::Daily);
                assert_eq!(tag.label, "Daily Race A");
                assert!(tag.auto);
                assert_eq!(app.overlay, Some(Overlay::EditLap));
                assert_eq!(app.edit_event_field.read(cx).content(), "Daily Race A");
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Lap saved"))
                );
            });
            simulate_keys(cx, "escape");
            entity.update(cx, |app, cx| app.toggle_open_edit_after_capture(cx));
            save_lap(
                &paths,
                "lap-2",
                captured_at,
                1000,
                "Suzuka Circuit",
                vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
            );
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_capture_event(
                        CaptureEvent::LapSaved {
                            lap_id: "lap-2".to_owned(),
                            lap_time_ms: 1000,
                        },
                        window,
                        cx,
                    );
                });
            });
            entity.read_with(cx, |app, _| {
                let tag = app.store.load("lap-2").unwrap().event.unwrap();
                assert_eq!(tag.id, "daily-suzuka");
                assert!(tag.auto);
                assert_eq!(app.overlay, None);
            });
            entity.update(cx, |app, cx| app.toggle_open_edit_after_capture(cx));
            save_lap(
                &paths,
                "lap-3",
                captured_at,
                1000,
                "Monza",
                vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
            );
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_capture_event(
                        CaptureEvent::LapSaved {
                            lap_id: "lap-3".to_owned(),
                            lap_time_ms: 1000,
                        },
                        window,
                        cx,
                    );
                });
            });
            entity.read_with(cx, |app, _| {
                assert!(app.store.load("lap-3").unwrap().event.is_none());
                assert_eq!(app.overlay, Some(Overlay::EditLap));
                assert_eq!(app.edit_lap_id.as_deref(), Some("lap-3"));
            });
            simulate_keys(cx, "escape");
            entity.update(cx, |app, cx| {
                let index = app
                    .library_rows(cx)
                    .iter()
                    .position(|summary| summary.lap_id == "lap-3")
                    .unwrap();
                app.library_selected = index;
            });
            simulate_keys(cx, "e");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::EditLap));
                assert_eq!(app.edit_lap_id.as_deref(), Some("lap-3"));
            });
            assert!(transport.requests().is_empty());
        });
    }

    #[test]
    fn integration_edit_suggestions_and_manual_event_save() {
        let paths = temp_paths("integration-edit-suggestions");
        let captured_at = "2026-11-22T10:00:00Z";
        let captured_ms = parse_rfc3339_ms(captured_at).unwrap();
        save_event_cache(
            &paths,
            vec![
                cached_event(
                    "event-a",
                    EventKind::TimeTrial,
                    "Time Trial A",
                    captured_ms - 1_800_000,
                    captured_ms + 1_800_000,
                    Some("Suzuka Circuit"),
                ),
                cached_event(
                    "event-b",
                    EventKind::Daily,
                    "Daily Race B",
                    captured_ms - 3_600_000,
                    captured_ms + 1_800_000,
                    Some("Suzuka Circuit"),
                ),
            ],
        );
        let mut book = ProfileBook::default();
        book.save(profile("driver_alpha", "Alpha"));
        book.save(profile("driver_beta", "Beta"));
        save_profile_book(&paths, &book);
        save_lap(
            &paths,
            "lap-1",
            captured_at,
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        with_app(paths, |entity, cx| {
            simulate_keys(cx, "e");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::EditLap));
                assert_eq!(app.edit_event_suggestions.len(), 2);
                assert_eq!(app.edit_event_suggestions[0].id, "event-a");
                assert_eq!(app.edit_driver_suggestions.len(), 2);
            });
            simulate_keys(cx, "secondary-shift-v");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.edit_event_field.read(cx).content(), "Time Trial A");
                assert_eq!(app.edit_event_kind, EventKind::TimeTrial);
            });
            simulate_keys(cx, "secondary-shift-v");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.edit_event_field.read(cx).content(), "Daily Race B");
                assert_eq!(app.edit_event_kind, EventKind::Daily);
            });
            simulate_keys(cx, "secondary-shift-v");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.edit_event_field.read(cx).content(), "Time Trial A");
                assert_eq!(app.edit_event_kind, EventKind::TimeTrial);
            });
            simulate_keys(cx, "secondary-shift-d");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.edit_driver_field.read(cx).content(), "driver_alpha");
            });
            simulate_keys(cx, "secondary-shift-d");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.edit_driver_field.read(cx).content(), "driver_beta");
            });
            simulate_keys(cx, "secondary-shift-d");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.edit_driver_field.read(cx).content(), "driver_alpha");
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                let record = app.store.load("lap-1").unwrap();
                let event = record.event.unwrap();
                assert_eq!(event.id, "event-a");
                assert_eq!(event.kind, EventKind::TimeTrial);
                assert_eq!(event.label, "Time Trial A");
                assert!(!event.auto);
                assert_eq!(record.driver_psn_id.as_deref(), Some("driver_alpha"));
            });
            simulate_keys(cx, "escape");
            simulate_keys(cx, "e");
            simulate_keys(cx, "secondary-shift-v");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.edit_event_field.update(cx, |field, cx| {
                        field.set_text("Custom Endurance", window, cx)
                    });
                });
            });
            simulate_keys(cx, "secondary-shift-e");
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.edit_event_kind, EventKind::Championship);
                assert_eq!(app.edit_event_field.read(cx).content(), "Custom Endurance");
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                let event = app.store.load("lap-1").unwrap().event.unwrap();
                assert_eq!(event.kind, EventKind::Championship);
                assert_eq!(event.label, "Custom Endurance");
                assert!(event.id.starts_with("manual-"));
                assert!(!event.auto);
                assert_eq!(event.start_ms, None);
                assert_eq!(event.end_ms, None);
            });
        });
    }

    #[test]
    fn integration_library_event_and_track_grouping_and_daily_repair() {
        let paths = temp_paths("integration-library-groups");
        let now = current_time_ms();
        save_lap(
            &paths,
            "lap-current",
            &iso_at(now - 60_000),
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        save_lap_event(
            &paths,
            "lap-current",
            Some(event_tag(
                "event-current",
                EventKind::TimeTrial,
                "Current Cup",
                Some(now - 3_600_000),
                Some(now + 3_600_000),
            )),
        );
        save_lap(
            &paths,
            "lap-untagged",
            &iso_at(now - 4 * 86_400_000),
            1000,
            "Monza",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        save_lap(
            &paths,
            "lap-past",
            &iso_at(now - 5_400_000),
            1000,
            "Spa",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        save_lap_event(
            &paths,
            "lap-past",
            Some(event_tag(
                "event-past",
                EventKind::TimeTrial,
                "Past Cup",
                Some(now - 7_200_000),
                Some(now - 3_600_000),
            )),
        );
        save_lap(
            &paths,
            "lap-legacy",
            "2020-01-12T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let legacy_start = parse_rfc3339_ms("2020-01-06T00:00:00Z").unwrap();
        let legacy_end = parse_rfc3339_ms("2020-01-12T23:59:59Z").unwrap();
        save_lap_event(
            &paths,
            "lap-legacy",
            Some(event_tag(
                "daily-legacy-2020-01-06 00:00:00",
                EventKind::Daily,
                "Legacy Daily",
                Some(legacy_start),
                Some(legacy_end),
            )),
        );
        with_app(paths, |entity, cx| {
            entity.read_with(cx, |app, cx| {
                let repaired = app.store.load("lap-legacy").unwrap().event.unwrap();
                assert_eq!(
                    repaired.start_ms,
                    Some(parse_rfc3339_ms("2020-01-06T07:00:00Z").unwrap())
                );
                assert_eq!(
                    repaired.end_ms,
                    Some(parse_rfc3339_ms("2020-01-13T06:59:59Z").unwrap())
                );
                let groups = app.library_groups(cx);
                let labels: Vec<&str> = groups.iter().map(|group| group.label.as_str()).collect();
                assert_eq!(
                    labels,
                    vec!["Current Cup", "No event", "Past Cup", "Legacy Daily"]
                );
                assert_eq!(groups[0].status, Some(EventStatus::Current));
                assert_eq!(groups[1].status, Some(EventStatus::Unknown));
                assert_eq!(groups[2].status, Some(EventStatus::Lapsed));
                assert_eq!(groups[3].status, Some(EventStatus::Lapsed));
                assert_eq!(groups[0].laps[0].lap_id, "lap-current");
                assert_eq!(groups[1].laps[0].lap_id, "lap-untagged");
                assert_eq!(groups[2].laps[0].lap_id, "lap-past");
                assert_eq!(groups[3].laps[0].lap_id, "lap-legacy");
            });
            entity.update(cx, |app, cx| {
                app.set_library_grouping(LibraryGrouping::Track, cx)
            });
            entity.read_with(cx, |app, cx| {
                let groups = app.library_groups(cx);
                let labels: Vec<&str> = groups.iter().map(|group| group.label.as_str()).collect();
                assert_eq!(labels, vec!["Suzuka Circuit", "Spa", "Monza"]);
                assert!(groups.iter().all(|group| group.status.is_none()));
                assert_eq!(groups[0].laps.len(), 2);
            });
        });
    }

    #[test]
    fn integration_library_groups_treat_malformed_capture_dates_as_newest() {
        let paths = temp_paths("integration-library-bad-date");
        save_lap(
            &paths,
            "lap-bad-date",
            "2026-99-99T99:99:99Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        save_lap_event(
            &paths,
            "lap-bad-date",
            Some(event_tag(
                "event-manual",
                EventKind::TimeTrial,
                "Manual Cup",
                None,
                None,
            )),
        );
        with_app(paths, |entity, cx| {
            entity.read_with(cx, |app, cx| {
                let groups = app.library_groups(cx);
                assert_eq!(groups.len(), 1);
                assert_eq!(groups[0].status, Some(EventStatus::Unknown));
            });
        });
    }

    #[test]
    fn integration_archive_profiles_round_trip() {
        let source = temp_paths("integration-archive-source");
        let target = source.cache_dir.join("roundtrip.zip");
        save_lap(
            &source,
            "lap-a",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let mut book = ProfileBook::default();
        book.set_owner(profile("driver_test", "Driver One"));
        book.save(profile("driver_two", "Driver Two"));
        save_profile_book(&source, &book);
        with_app(source, |entity, cx| {
            simulate_keys(cx, "secondary-e");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.start_export_archive(window, cx));
            });
            cx.simulate_new_path_selection({
                let target = target.clone();
                move |_| Some(target.clone())
            });
            for _ in 0..200 {
                cx.run_until_parked();
                cx.update(|window, cx| {
                    entity.update(cx, |app, cx| app.tick(window, cx));
                });
                if target.exists() && entity.read_with(cx, |app, _| app.export_task.is_none()) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(target.is_file(), "archive was not written");
        });
        let bytes = fs::read(&target).unwrap();
        assert!(
            bytes
                .windows("profiles.json".len())
                .any(|window| window == b"profiles.json"),
            "archive should include profiles.json"
        );
        let fresh = temp_paths("integration-archive-fresh");
        let import_path = target.to_string_lossy().to_string();
        with_app(fresh.clone(), |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.submit_import_path(&import_path, window, cx);
                });
            });
            for _ in 0..200 {
                cx.run_until_parked();
                cx.update(|window, cx| {
                    entity.update(cx, |app, cx| app.tick(window, cx));
                });
                if entity.read_with(cx, |app, _| {
                    app.import_task.is_none() && !app.library.is_empty()
                }) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            entity.read_with(cx, |app, _| {
                assert_eq!(app.library.len(), 1);
                assert_eq!(app.library[0].lap_id, "lap-a");
                assert_eq!(
                    app.profile_book.profile("driver_test").unwrap().nickname,
                    "Driver One"
                );
                assert_eq!(
                    app.profile_book.profile("driver_two").unwrap().nickname,
                    "Driver Two"
                );
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Backup imported: 1 laps"))
                );
            });
            let saved = DriverProfileStore::new(&fresh.config_dir).load();
            assert_eq!(saved.profile("driver_test").unwrap().nickname, "Driver One");
            assert_eq!(saved.profile("driver_two").unwrap().nickname, "Driver Two");
        });
    }

    #[test]
    fn file_route_opened_archive_prefills_archive_import_overlay() {
        let paths = temp_paths("open-archive");
        let archive = paths.cache_dir.join("Backup.ZIP");
        fs::write(&archive, b"not a real archive").unwrap();
        with_app(paths, |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_paths(std::slice::from_ref(&archive), window, cx);
                });
            });
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert_eq!(
                    app.import_field.read(cx).content(),
                    archive.display().to_string()
                );
                assert!(!app.capture.is_running());
            });
        });
    }

    #[test]
    fn file_route_opened_video_starts_replay_import_for_selected_lap() {
        let paths = temp_paths("open-video");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let clip = paths.cache_dir.join("clip.MOV");
        fs::write(&clip, b"not a real clip").unwrap();
        with_app(paths, |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_paths(std::slice::from_ref(&clip), window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                let screen = app.replay_screen.as_ref().expect("replay screen opens");
                assert_eq!(screen.lap_id, "lap-1");
                assert!(app.replay_job.is_some());
                assert!(!app.capture.is_running());
            });
            entity.update(cx, |app, _| app.close_replay_screen());
        });
    }

    #[test]
    fn file_route_opened_video_without_selected_lap_prompts_and_leaves_state_unchanged() {
        let paths = temp_paths("open-video-no-lap");
        let clip = paths.cache_dir.join("clip.mp4");
        fs::write(&clip, b"not a real clip").unwrap();
        let settings_before = paths.config_dir.join("settings.json");
        with_app(paths.clone(), |entity, cx| {
            entity.read_with(cx, |app, _| {
                assert_eq!(
                    app.settings,
                    Settings {
                        onboarding_complete: true,
                        seed_version: 1,
                        ..Settings::default()
                    }
                );
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_paths(std::slice::from_ref(&clip), window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert!(app.replay_screen.is_none());
                assert!(app.overlay.is_none());
                assert!(!app.capture.is_running());
                assert_eq!(
                    app.settings,
                    Settings {
                        onboarding_complete: true,
                        seed_version: 1,
                        ..Settings::default()
                    }
                );
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("Select a lap"))
                );
            });
            assert!(settings_before.exists());
        });
    }

    #[test]
    fn file_route_unsupported_and_missing_paths_show_notices_without_changing_state() {
        let paths = temp_paths("open-invalid");
        let unsupported = paths.cache_dir.join("notes.txt");
        fs::write(&unsupported, b"text").unwrap();
        let missing = paths.cache_dir.join("missing.zip");
        let directory = paths.cache_dir.join("folder.zip");
        fs::create_dir_all(&directory).unwrap();
        with_app(paths, |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_paths(std::slice::from_ref(&unsupported), window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert!(app.overlay.is_none());
                assert!(app.replay_screen.is_none());
                assert!(!app.capture.is_running());
                assert!(app.notice.as_ref().is_some_and(|notice| {
                    notice.text.contains(&unsupported.display().to_string())
                        && notice.text.contains("unsupported")
                }));
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_paths(std::slice::from_ref(&missing), window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert!(app.overlay.is_none());
                assert!(app.replay_screen.is_none());
                assert!(!app.capture.is_running());
                assert!(app.notice.as_ref().is_some_and(|notice| {
                    notice.text.contains(&missing.display().to_string())
                        && notice.text.contains("not found")
                }));
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.open_paths(std::slice::from_ref(&directory), window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert!(app.overlay.is_none());
                assert!(app.replay_screen.is_none());
                assert!(!app.capture.is_running());
                assert!(app.notice.as_ref().is_some_and(|notice| {
                    notice.text.contains(&directory.display().to_string())
                        && notice.text.contains("is a folder, not a file")
                }));
            });
        });
    }

    #[test]
    fn file_route_dropping_multiple_paths_processes_supported_files_without_panic() {
        let paths = temp_paths("drop-multiple");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let archive = paths.cache_dir.join("backup.zip");
        let clip = paths.cache_dir.join("clip.mp4");
        let unsupported = paths.cache_dir.join("notes.txt");
        let missing = paths.cache_dir.join("missing.m4v");
        for path in [&archive, &clip, &unsupported] {
            fs::write(path, b"fixture").unwrap();
        }
        with_app(paths, |entity, cx| {
            let first_drop =
                ExternalPaths([unsupported.clone(), archive.clone()].into_iter().collect());
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_dropped_paths(&first_drop, window, cx);
                });
            });
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert_eq!(
                    app.import_field.read(cx).content(),
                    archive.display().to_string()
                );
                assert!(
                    app.notice
                        .as_ref()
                        .is_some_and(|notice| notice.text.contains("notes.txt"))
                );
            });

            let second_drop = ExternalPaths([missing.clone(), clip.clone()].into_iter().collect());
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_dropped_paths(&second_drop, window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(
                    app.replay_screen
                        .as_ref()
                        .map(|screen| screen.lap_id.as_str()),
                    Some("lap-1")
                );
                assert!(app.replay_job.is_some());
                assert!(app.notice.as_ref().is_some_and(|notice| {
                    notice.text.contains(&missing.display().to_string())
                }));
                assert!(!app.capture.is_running());
            });
            entity.update(cx, |app, _| app.close_replay_screen());
        });
    }

    #[test]
    fn file_route_shell_open_files_routes_to_window_and_focus_keeps_single_window() {
        let paths = temp_paths("shell-open-files");
        let archive = paths.cache_dir.join("backup.zip");
        fs::write(&archive, b"fixture").unwrap();
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| {
            shell.open_window(cx);
            shell.spawn_command_loop(cx).detach();
        });
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);

        services
            .commands
            .send(ShellCommand::OpenFiles(vec![archive.clone()]))
            .unwrap();
        app.executor().advance_clock(crate::shell::POLL_INTERVAL);
        app.run_until_parked();
        let handle = app.update(|cx| cx.windows()[0]);
        let (overlay, content) = handle
            .read::<AppState, _, _>(&app, |state, app| {
                let state = state.read(app);
                (
                    state.overlay,
                    state.import_field.read(app).content().to_owned(),
                )
            })
            .unwrap();
        assert_eq!(overlay, Some(Overlay::ImportArchive));
        assert_eq!(content, archive.display().to_string());

        services.commands.send(ShellCommand::FocusWindow).unwrap();
        app.executor().advance_clock(crate::shell::POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
    }

    #[test]
    fn file_route_multiple_supported_archives_open_first_and_show_notice() {
        let paths = temp_paths("drop-multiple-archives");
        let first = paths.cache_dir.join("first.zip");
        let second = paths.cache_dir.join("second.zip");
        fs::write(&first, b"fixture").unwrap();
        fs::write(&second, b"fixture").unwrap();
        with_app(paths, |entity, cx| {
            let dropped = ExternalPaths([first.clone(), second.clone()].into_iter().collect());
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_dropped_paths(&dropped, window, cx);
                });
            });
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert_eq!(
                    app.import_field.read(cx).content(),
                    first.display().to_string()
                );
                assert_ne!(
                    app.import_field.read(cx).content(),
                    second.display().to_string()
                );
                assert!(app.notice.as_ref().is_some_and(|notice| {
                    notice.text.contains("Multiple files were provided")
                        && notice.text.contains(&first.display().to_string())
                }));
            });
        });
    }

    #[test]
    fn file_route_multiple_supported_videos_open_first_and_show_notice() {
        let paths = temp_paths("drop-multiple-videos");
        save_lap(
            &paths,
            "lap-1",
            "2026-11-22T10:00:00Z",
            1000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let first = paths.cache_dir.join("first.mp4");
        let second = paths.cache_dir.join("second.mp4");
        fs::write(&first, b"fixture").unwrap();
        fs::write(&second, b"fixture").unwrap();
        with_app(paths, |entity, cx| {
            let dropped = ExternalPaths([first.clone(), second.clone()].into_iter().collect());
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_dropped_paths(&dropped, window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(
                    app.replay_screen
                        .as_ref()
                        .map(|screen| screen.lap_id.as_str()),
                    Some("lap-1")
                );
                assert!(app.notice.as_ref().is_some_and(|notice| {
                    notice.text.contains("Multiple files were provided")
                        && notice.text.contains(&first.display().to_string())
                }));
            });
            entity.update(cx, |app, _| app.close_replay_screen());
        });
    }

    #[test]
    fn file_route_multiple_videos_without_selected_lap_prompt_for_lap() {
        let paths = temp_paths("drop-multiple-videos-no-lap");
        let first = paths.cache_dir.join("first.mp4");
        let second = paths.cache_dir.join("second.mp4");
        fs::write(&first, b"fixture").unwrap();
        fs::write(&second, b"fixture").unwrap();
        with_app(paths, |entity, cx| {
            let dropped = ExternalPaths([first.clone(), second.clone()].into_iter().collect());
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.handle_dropped_paths(&dropped, window, cx);
                });
            });
            entity.read_with(cx, |app, _| {
                assert!(app.replay_screen.is_none());
                assert!(app.overlay.is_none());
                assert!(!app.capture.is_running());
                assert!(app.notice.as_ref().is_some_and(|notice| {
                    notice
                        .text
                        .contains("Select a lap before importing a replay clip")
                        && !notice.text.contains("Multiple files were provided")
                }));
            });
        });
    }

    #[test]
    fn file_route_primary_launch_args_route_to_initial_window() {
        let paths = temp_paths("primary-launch-args");
        let archive = paths.cache_dir.join("backup.zip");
        fs::write(&archive, b"fixture").unwrap();
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| {
            queue_initial_open_paths(&services.commands, vec![archive.clone()]);
            shell.open_window(cx);
            shell.spawn_command_loop(cx).detach();
        });
        app.executor().advance_clock(crate::shell::POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
        let handle = app.update(|cx| cx.windows()[0]);
        let (overlay, content) = handle
            .read::<AppState, _, _>(&app, |state, app| {
                let state = state.read(app);
                (
                    state.overlay,
                    state.import_field.read(app).content().to_owned(),
                )
            })
            .unwrap();
        assert_eq!(overlay, Some(Overlay::ImportArchive));
        assert_eq!(content, archive.display().to_string());
    }

    #[test]
    fn file_route_root_drop_event_routes_archive_path() {
        use gpui::FileDropEvent;

        let paths = temp_paths("root-drop");
        let archive = paths.cache_dir.join("backup.zip");
        fs::write(&archive, b"fixture").unwrap();
        with_app(paths, |entity, cx| {
            let position = point(px(100.), px(100.));
            cx.simulate_event(FileDropEvent::Entered {
                position,
                paths: ExternalPaths([archive.clone()].into_iter().collect()),
            });
            cx.simulate_event(FileDropEvent::Pending { position });
            cx.simulate_event(FileDropEvent::Submit { position });
            entity.read_with(cx, |app, cx| {
                assert_eq!(app.overlay, Some(Overlay::ImportArchive));
                assert_eq!(
                    app.import_field.read(cx).content(),
                    archive.display().to_string()
                );
            });
        });
    }

    #[test]
    fn file_route_shell_open_files_opens_window_and_routes() {
        let paths = temp_paths("shell-open-no-window");
        let archive = paths.cache_dir.join("backup.zip");
        fs::write(&archive, b"fixture").unwrap();
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        let shell = Shell::new(services.clone(), None, ShellOs::Linux, None);
        let app = TestAppContext::single();
        app.update(bind_keys);
        app.update(|cx| {
            shell.spawn_command_loop(cx).detach();
        });
        assert_eq!(app.update(|cx| cx.windows().len()), 0);

        services
            .commands
            .send(ShellCommand::OpenFiles(vec![archive.clone()]))
            .unwrap();
        app.executor().advance_clock(crate::shell::POLL_INTERVAL);
        app.run_until_parked();
        assert_eq!(app.update(|cx| cx.windows().len()), 1);
        let handle = app.update(|cx| cx.windows()[0]);
        let (overlay, content) = handle
            .read::<AppState, _, _>(&app, |state, app| {
                let state = state.read(app);
                (
                    state.overlay,
                    state.import_field.read(app).content().to_owned(),
                )
            })
            .unwrap();
        assert_eq!(overlay, Some(Overlay::ImportArchive));
        assert_eq!(content, archive.display().to_string());
    }

    const UPDATE_PUBLIC_KEY: &str = "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=";
    const UPDATE_FEED_JSON: &str = r#"{"manifest":{"channel":"preview","version":"0.2.0","build":200,"url":"https://updates.example.test/LapCraft-Preview.AppImage","notes":"Faster lap review.","sha256":"c6ccb462c9d9e8e29674c883eb3f0b89ec15079ec0c39acdab70e4311f140d34"},"signature":"zwEkQzV8Z8B5xcUgik648dYn+UFwxnfnHRGqdsMZZJLcEsYavxKauSVZPzoE8jShcaRsXI5Ny19+nqw2otBfCw=="}"#;
    const UPDATE_FEED_URL: &str = "https://updates.example.test/desktop-latest.json";
    const UPDATE_ASSET_URL: &str = "https://updates.example.test/LapCraft-Preview.AppImage";
    const UPDATE_BODY: &[u8] = b"new-appimage-payload";

    fn update_build(
        channel: BuildChannel,
        feed_url: &'static str,
        public_key: &'static str,
    ) -> BuildInfo {
        BuildInfo {
            channel,
            app_id: channel.app_id(),
            app_name: channel.app_name(),
            data_dir_name: channel.data_dir_name(),
            api_base: "https://updates.example.test",
            update_feed_url: feed_url,
            version: "0.1.0",
            build_number: 100,
            public_key_b64: public_key,
        }
    }

    enum FakeUpdateReply {
        Ok {
            status: u16,
            content_length: Option<u64>,
            body: Vec<u8>,
            chunk_size: usize,
        },
        Polling {
            first_chunk: Vec<u8>,
            content_length: Option<u64>,
        },
        Error(String),
    }

    impl FakeUpdateReply {
        fn ok(body: impl Into<Vec<u8>>) -> Self {
            let body = body.into();
            Self::Ok {
                status: 200,
                content_length: Some(body.len() as u64),
                body,
                chunk_size: 1024,
            }
        }

        fn chunked(body: impl Into<Vec<u8>>, chunk_size: usize) -> Self {
            let body = body.into();
            Self::Ok {
                status: 200,
                content_length: Some(body.len() as u64),
                body,
                chunk_size,
            }
        }

        fn polling(first_chunk: Vec<u8>, content_length: Option<u64>) -> Self {
            Self::Polling {
                first_chunk,
                content_length,
            }
        }

        fn error(message: &str) -> Self {
            Self::Error(message.to_owned())
        }
    }

    struct ChunkReader {
        data: Vec<u8>,
        offset: usize,
        chunk_size: usize,
    }

    impl Read for ChunkReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.offset >= self.data.len() {
                return Ok(0);
            }
            let count = buffer
                .len()
                .min(self.chunk_size)
                .min(self.data.len() - self.offset);
            buffer[..count].copy_from_slice(&self.data[self.offset..self.offset + count]);
            self.offset += count;
            Ok(count)
        }
    }

    struct PollingReader {
        first_chunk: Vec<u8>,
        sent_first: bool,
    }

    impl Read for PollingReader {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if !self.sent_first {
                self.sent_first = true;
                let count = buffer.len().min(self.first_chunk.len());
                buffer[..count].copy_from_slice(&self.first_chunk[..count]);
                return Ok(count);
            }
            std::thread::sleep(Duration::from_millis(20));
            Err(io::Error::from(io::ErrorKind::WouldBlock))
        }
    }

    struct FakeUpdateTransport {
        requests: Mutex<Vec<UpdateRequest>>,
        replies: Mutex<VecDeque<FakeUpdateReply>>,
    }

    impl FakeUpdateTransport {
        fn new(replies: impl IntoIterator<Item = FakeUpdateReply>) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                replies: Mutex::new(replies.into_iter().collect()),
            })
        }

        fn requests(&self) -> Vec<UpdateRequest> {
            self.requests.lock().unwrap().clone()
        }

        fn urls(&self) -> Vec<String> {
            self.requests()
                .into_iter()
                .map(|request| request.url)
                .collect()
        }
    }

    impl UpdateTransport for FakeUpdateTransport {
        fn get(&self, request: &UpdateRequest) -> Result<UpdateResponse, String> {
            self.requests.lock().unwrap().push(request.clone());
            let reply = self
                .replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| FakeUpdateReply::Error("unexpected request".to_owned()));
            match reply {
                FakeUpdateReply::Ok {
                    status,
                    content_length,
                    body,
                    chunk_size,
                } => Ok(UpdateResponse {
                    status,
                    content_length,
                    body: Box::new(ChunkReader {
                        data: body,
                        offset: 0,
                        chunk_size,
                    }),
                }),
                FakeUpdateReply::Polling {
                    first_chunk,
                    content_length,
                } => Ok(UpdateResponse {
                    status: 200,
                    content_length,
                    body: Box::new(PollingReader {
                        first_chunk,
                        sent_first: false,
                    }),
                }),
                FakeUpdateReply::Error(message) => Err(message),
            }
        }
    }

    fn update_services(
        paths: AppPaths,
        transport: Arc<dyn UpdateTransport>,
        build: BuildInfo,
        resolve_plan: impl Fn(&Path) -> Result<InstallPlan, InstallError> + Send + Sync + 'static,
    ) -> Arc<AppServices> {
        let clock: Arc<dyn Fn() -> i64 + Send + Sync> = Arc::new(current_time_ms);
        update_services_with_clock(paths, transport, build, clock, resolve_plan)
    }

    fn update_services_with_clock(
        paths: AppPaths,
        transport: Arc<dyn UpdateTransport>,
        build: BuildInfo,
        now_ms: Arc<dyn Fn() -> i64 + Send + Sync>,
        resolve_plan: impl Fn(&Path) -> Result<InstallPlan, InstallError> + Send + Sync + 'static,
    ) -> Arc<AppServices> {
        Arc::new(
            AppServices::new(
                paths,
                Arc::new(MemorySecretStore::new()),
                Arc::new(CaptureRuntime::new()),
                ActivationConfig::noop(),
                Arc::new(NoopStatusItem),
            )
            .with_update(UpdateEnvironment {
                build,
                transport,
                resolve_plan: Arc::new(resolve_plan),
                now_ms,
            }),
        )
    }

    fn with_update_app(
        services: Arc<AppServices>,
        test: impl FnOnce(Entity<AppState>, &mut VisualTestContext),
    ) {
        let mut app = TestAppContext::single();
        app.update(bind_keys);
        let (entity, cx) =
            app.add_window_view(|window, cx| AppState::new_with_services(services, window, cx));
        test(entity, cx);
    }

    fn accept_update_for(entity: &Entity<AppState>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.accept_update(window, cx));
        });
    }

    fn cancel_update_for(entity: &Entity<AppState>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            entity.update(cx, |app, cx| app.cancel_update_download(window, cx));
        });
    }

    fn no_update_partials(root: &Path) -> bool {
        match fs::read_dir(root) {
            Ok(entries) => entries
                .flatten()
                .all(|entry| !entry.file_name().to_string_lossy().ends_with(".partial")),
            Err(_) => true,
        }
    }

    #[test]
    fn update_check_schedule_and_availability_name_channel() {
        assert!(update_check_due(0, 1_000));
        let checked = 10_000;
        assert!(!update_check_due(
            checked,
            checked + lapcraft_app::UPDATE_CHECK_INTERVAL_MS - 1
        ));
        assert!(update_check_due(
            checked,
            checked + lapcraft_app::UPDATE_CHECK_INTERVAL_MS
        ));

        let preview_missing_key = update_build(BuildChannel::Preview, UPDATE_FEED_URL, "");
        let reason = update_unavailable_reason(&preview_missing_key).expect("missing key");
        let message = reason.message(BuildChannel::Preview);
        assert!(message.contains("unavailable"));
        assert!(message.contains("preview"));
        assert!(message.contains("signing key"));

        let stable_missing_feed = update_build(
            BuildChannel::Stable,
            "https://updates.example.test/stable.json",
            UPDATE_PUBLIC_KEY,
        );
        assert_eq!(update_unavailable_reason(&stable_missing_feed), None);
        let mut broken_feed = stable_missing_feed;
        broken_feed.update_feed_url = "";
        let reason = update_unavailable_reason(&broken_feed).expect("missing feed");
        assert_eq!(reason, UpdateUnavailableReason::MissingFeed);
        let message = reason.message(BuildChannel::Stable);
        assert!(message.contains("unavailable"));
        assert!(message.contains("stable"));
        assert!(message.contains("no update feed is configured"));
        assert!(!message.contains("HTTPS"));

        let mut insecure_feed = stable_missing_feed;
        insecure_feed.update_feed_url = "http://updates.example.test/stable.json";
        let reason = update_unavailable_reason(&insecure_feed).expect("insecure feed");
        assert_eq!(reason, UpdateUnavailableReason::InsecureFeed);
        let message = reason.message(BuildChannel::Stable);
        assert!(message.contains("unavailable"));
        assert!(message.contains("stable"));
        assert!(message.contains("HTTPS"));
        assert!(!message.contains("no update feed is configured"));

        let mut preview_insecure = preview_missing_key;
        preview_insecure.public_key_b64 = UPDATE_PUBLIC_KEY;
        preview_insecure.update_feed_url = "http://updates.example.test/preview.json";
        assert_eq!(
            update_unavailable_reason(&preview_insecure),
            Some(UpdateUnavailableReason::InsecureFeed)
        );
    }

    #[test]
    fn update_launch_check_respects_24h_interval_and_manual_check_runs() {
        let paths = temp_paths("update-interval-recent");
        Settings {
            update_last_checked_ms: current_time_ms() - 1_000,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let transport = FakeUpdateTransport::new([FakeUpdateReply::ok(UPDATE_FEED_JSON)]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let services = update_services(paths, transport.clone(), build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            assert!(transport.requests().is_empty());
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Idle);
            });

            entity.update(cx, |app, cx| app.check_for_updates_manual(cx));
            drive_app(&entity, cx);
            assert_eq!(transport.urls(), vec![UPDATE_FEED_URL.to_owned()]);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
                assert_eq!(app.update_coordinator.offer().unwrap().version, "0.2.0");
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Available);
            });
        });

        let paths = temp_paths("update-interval-stale");
        Settings {
            update_last_checked_ms: current_time_ms()
                - lapcraft_app::UPDATE_CHECK_INTERVAL_MS
                - 1_000,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let transport = FakeUpdateTransport::new([FakeUpdateReply::ok(UPDATE_FEED_JSON)]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let services = update_services(paths.clone(), transport.clone(), build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            assert_eq!(transport.urls(), vec![UPDATE_FEED_URL.to_owned()]);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });
        });
        assert!(Settings::load(&paths.config_dir.join("settings.json")).update_last_checked_ms > 0);
    }

    #[test]
    fn automatic_update_check_failure_is_quiet_and_manual_failure_shows_error() {
        let paths = temp_paths("update-auto-manual-error");
        let transport = FakeUpdateTransport::new([
            FakeUpdateReply::error("network offline"),
            FakeUpdateReply::error("network offline"),
        ]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let services = update_services(paths.clone(), transport.clone(), build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            assert_eq!(transport.requests().len(), 1);
            entity.read_with(cx, |app, _| {
                assert!(app.notice.is_none());
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Idle);
            });
            assert!(
                Settings::load(&paths.config_dir.join("settings.json")).update_last_checked_ms > 0
            );

            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("check for updates", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            drive_app(&entity, cx);
            assert_eq!(transport.requests().len(), 2);
            entity.read_with(cx, |app, _| {
                let notice = app.notice.as_ref().expect("manual error notice");
                assert_eq!(notice.kind, NoticeKind::Error);
                assert!(notice.text.contains("Could not check for updates"));
                assert!(notice.text.contains("network offline"));
                assert!(matches!(
                    app.update_coordinator.status(),
                    UpdateStatus::Failed { .. }
                ));
            });
        });
    }

    #[test]
    fn update_prompt_offer_skips_install_until_accept_and_later_dismisses() {
        let paths = temp_paths("update-later");
        let installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        fs::write(&installed, b"old-binary").unwrap();
        let transport = FakeUpdateTransport::new([FakeUpdateReply::ok(UPDATE_FEED_JSON)]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let install_path = installed.clone();
        let services = update_services(paths, transport.clone(), build, move |_| {
            Ok(InstallPlan::LinuxAppImage {
                installed_path: install_path.clone(),
            })
        });
        with_update_app(services.clone(), |entity, cx| {
            drive_app(&entity, cx);
            assert_eq!(transport.urls(), vec![UPDATE_FEED_URL.to_owned()]);
            assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
                let offer = app.update_coordinator.offer().unwrap();
                assert_eq!(offer.version, "0.2.0");
                assert_eq!(offer.notes, "Faster lap review.");
            });

            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.later_update(window, cx));
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Idle);
                assert!(app.update_coordinator.offer().is_none());
            });
            assert_eq!(transport.requests().len(), 1);
            assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
            assert_eq!(services.try_recv_command(), None);
        });
    }

    #[test]
    fn update_accept_downloads_verifies_installs_and_requests_relaunch() {
        let paths = temp_paths("update-install");
        let installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        fs::write(&installed, b"old-binary").unwrap();
        let transport = FakeUpdateTransport::new([
            FakeUpdateReply::ok(UPDATE_FEED_JSON),
            FakeUpdateReply::chunked(UPDATE_BODY.to_vec(), 4),
        ]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let install_path = installed.clone();
        let services = update_services(paths.clone(), transport.clone(), build, move |_| {
            Ok(InstallPlan::LinuxAppImage {
                installed_path: install_path.clone(),
            })
        });
        with_update_app(services.clone(), |entity, cx| {
            drive_app(&entity, cx);
            assert_eq!(transport.requests().len(), 1);
            assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });

            accept_update_for(&entity, cx);
            drive_app(&entity, cx);
            let requests = transport.requests();
            assert_eq!(requests.len(), 2);
            assert_eq!(requests[0].url, UPDATE_FEED_URL);
            assert_eq!(requests[0].accept, "application/json");
            assert_eq!(requests[1].url, UPDATE_ASSET_URL);
            assert_eq!(requests[1].accept, "application/octet-stream");
            assert_eq!(fs::read(&installed).unwrap(), UPDATE_BODY);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(
                    app.update_coordinator.status(),
                    &UpdateStatus::Installed {
                        version: "0.2.0".to_owned()
                    }
                );
            });
            match services.try_recv_command() {
                Some(ShellCommand::Relaunch(command)) => {
                    assert_eq!(command.program, installed);
                    assert!(command.args.is_empty());
                }
                other => panic!("expected relaunch command, got {other:?}"),
            }
            assert!(
                Settings::load(&paths.config_dir.join("settings.json")).update_last_checked_ms > 0
            );
        });
    }

    #[test]
    fn update_download_failure_shows_error_notice_and_leaves_installed_app() {
        let paths = temp_paths("update-download-failure");
        let installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        fs::write(&installed, b"old-binary").unwrap();
        let transport = FakeUpdateTransport::new([
            FakeUpdateReply::ok(UPDATE_FEED_JSON),
            FakeUpdateReply::ok(b"tampered-update".to_vec()),
        ]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let install_path = installed.clone();
        let services = update_services(paths.clone(), transport.clone(), build, move |_| {
            Ok(InstallPlan::LinuxAppImage {
                installed_path: install_path.clone(),
            })
        });
        with_update_app(services.clone(), |entity, cx| {
            drive_app(&entity, cx);
            accept_update_for(&entity, cx);
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                let notice = app.notice.as_ref().expect("download error notice");
                assert_eq!(notice.kind, NoticeKind::Error);
                assert!(notice.text.contains("Could not download update"));
                assert!(notice.text.contains("checksum mismatch"));
                assert!(matches!(
                    app.update_coordinator.status(),
                    UpdateStatus::Failed { .. }
                ));
            });
            assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
            assert_eq!(services.try_recv_command(), None);
            assert!(no_update_partials(&update_staging_root(&paths)));
        });
    }

    #[test]
    fn update_install_failure_shows_error_notice_and_keeps_installed_app() {
        let paths = temp_paths("update-install-failure");
        let missing_installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        let transport = FakeUpdateTransport::new([
            FakeUpdateReply::ok(UPDATE_FEED_JSON),
            FakeUpdateReply::chunked(UPDATE_BODY.to_vec(), 4),
        ]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let install_path = missing_installed.clone();
        let services = update_services(paths.clone(), transport, build, move |_| {
            Ok(InstallPlan::LinuxAppImage {
                installed_path: install_path.clone(),
            })
        });
        with_update_app(services.clone(), |entity, cx| {
            drive_app(&entity, cx);
            accept_update_for(&entity, cx);
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                let notice = app.notice.as_ref().expect("install error notice");
                assert_eq!(notice.kind, NoticeKind::Error);
                assert!(notice.text.contains("Could not install update"));
                assert!(matches!(
                    app.update_coordinator.status(),
                    UpdateStatus::Failed { .. }
                ));
            });
            assert!(!missing_installed.exists());
            assert_eq!(services.try_recv_command(), None);
        });
    }

    #[test]
    fn update_package_manager_owned_install_names_manager_without_download() {
        let paths = temp_paths("update-package-manager");
        let installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        fs::write(&installed, b"old-binary").unwrap();
        let transport = FakeUpdateTransport::new([FakeUpdateReply::ok(UPDATE_FEED_JSON)]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let services = update_services(paths, transport.clone(), build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services.clone(), |entity, cx| {
            drive_app(&entity, cx);
            accept_update_for(&entity, cx);
            drive_app(&entity, cx);
            assert_eq!(transport.urls(), vec![UPDATE_FEED_URL.to_owned()]);
            assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                let notice = app.notice.as_ref().expect("package manager notice");
                assert_eq!(notice.kind, NoticeKind::Info);
                assert!(notice.text.contains("AUR"));
                assert!(notice.text.contains("preview"));
                assert_eq!(
                    app.update_coordinator.status(),
                    &UpdateStatus::PackageManagerOwned {
                        version: "0.2.0".to_owned(),
                        manager: "AUR".to_owned(),
                    }
                );
            });
            assert_eq!(services.try_recv_command(), None);
        });
    }

    #[test]
    fn update_download_cancel_cleans_partial_and_closes_prompt() {
        let paths = temp_paths("update-cancel");
        let installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        fs::write(&installed, b"old-binary").unwrap();
        let transport = FakeUpdateTransport::new([
            FakeUpdateReply::ok(UPDATE_FEED_JSON),
            FakeUpdateReply::polling(UPDATE_BODY[..4].to_vec(), Some(UPDATE_BODY.len() as u64)),
        ]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let install_path = installed.clone();
        let services = update_services(paths.clone(), transport.clone(), build, move |_| {
            Ok(InstallPlan::LinuxAppImage {
                installed_path: install_path.clone(),
            })
        });
        with_update_app(services.clone(), |entity, cx| {
            drive_app(&entity, cx);
            accept_update_for(&entity, cx);
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                cx.update(|window, cx| {
                    entity.update(cx, |app, cx| app.tick(window, cx));
                });
                let downloading = entity.read_with(cx, |app, _| {
                    matches!(
                        app.update_coordinator.status(),
                        UpdateStatus::Downloading { downloaded, .. } if *downloaded > 0
                    )
                });
                if downloading {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "download did not report progress"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
                assert!(matches!(
                    app.update_coordinator.status(),
                    UpdateStatus::Downloading { .. }
                ));
            });

            cancel_update_for(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Idle);
                let notice = app.notice.as_ref().expect("cancel notice");
                assert_eq!(notice.text, "Update cancelled");
            });
            assert_eq!(fs::read(&installed).unwrap(), b"old-binary");
            let staging = update_staging_root(&paths);
            let deadline = Instant::now() + Duration::from_secs(3);
            while !no_update_partials(&staging) {
                assert!(Instant::now() < deadline, "partial file not cleaned");
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(services.try_recv_command(), None);
        });
    }

    #[test]
    fn update_unavailable_about_and_palette_name_channel_without_requests() {
        let paths = temp_paths("update-unavailable");
        let transport = FakeUpdateTransport::new(Vec::new());
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, "");
        let services = update_services(paths, transport.clone(), build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            assert!(transport.requests().is_empty());
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_about_pill().0, "Unavailable");
                let description = app.update_about_description();
                assert!(description.contains("unavailable"));
                assert!(description.contains("preview"));
                assert!(description.contains("signing key"));
                assert_eq!(
                    app.palette_command_unavailable(PaletteCommand::CheckForUpdates),
                    Some("Unavailable in preview build")
                );
            });
            assert_eq!(
                filter_palette("check for updates"),
                vec![PaletteCommand::CheckForUpdates]
            );
            simulate_keys(cx, "secondary-k");
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.palette_field.update(cx, |field, cx| {
                        field.set_text("check for updates", window, cx)
                    });
                });
            });
            simulate_keys(cx, "enter");
            entity.read_with(cx, |app, _| {
                let notice = app.notice.as_ref().expect("unavailable notice");
                assert_eq!(notice.kind, NoticeKind::Info);
                assert!(notice.text.contains("unavailable"));
                assert!(notice.text.contains("preview"));
                assert!(notice.text.contains("signing key"));
            });
            assert!(transport.requests().is_empty());
        });
    }

    #[test]
    fn manual_update_check_up_to_date_shows_notice() {
        let paths = temp_paths("update-up-to-date");
        Settings {
            update_last_checked_ms: current_time_ms() - 1_000,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let transport = FakeUpdateTransport::new([FakeUpdateReply::ok(UPDATE_FEED_JSON)]);
        let mut build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        build.version = "0.2.0";
        let services = update_services(paths, transport.clone(), build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            assert!(transport.requests().is_empty());
            entity.update(cx, |app, cx| app.check_for_updates_manual(cx));
            drive_app(&entity, cx);
            assert_eq!(transport.urls(), vec![UPDATE_FEED_URL.to_owned()]);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::UpToDate);
                let notice = app.notice.as_ref().expect("up to date notice");
                assert_eq!(notice.kind, NoticeKind::Info);
                assert_eq!(notice.text, "LapCraft is up to date");
            });
        });
    }

    #[test]
    fn periodic_update_check_runs_after_24h_while_window_stays_open() {
        let paths = temp_paths("update-periodic");
        let last_checked = 999_000_i64;
        Settings {
            update_last_checked_ms: last_checked,
            onboarding_complete: true,
            seed_version: 1,
            ..Settings::default()
        }
        .save(&paths.config_dir.join("settings.json"))
        .unwrap();
        let clock = Arc::new(AtomicI64::new(1_000_000));
        let clock_value = clock.clone();
        let now_ms: Arc<dyn Fn() -> i64 + Send + Sync> =
            Arc::new(move || clock_value.load(Ordering::SeqCst));
        let transport = FakeUpdateTransport::new([FakeUpdateReply::error("offline")]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let services =
            update_services_with_clock(paths.clone(), transport.clone(), build, now_ms, |_| {
                Ok(InstallPlan::PackageManagerOwned {
                    manager: "AUR".to_owned(),
                })
            });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            assert!(transport.requests().is_empty());
            clock.store(1_000_000 + 3_600_000, Ordering::SeqCst);
            drive_app(&entity, cx);
            assert!(transport.requests().is_empty());

            let due = last_checked + lapcraft_app::UPDATE_CHECK_INTERVAL_MS + 1;
            clock.store(due, Ordering::SeqCst);
            drive_app(&entity, cx);
            assert_eq!(transport.urls(), vec![UPDATE_FEED_URL.to_owned()]);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Idle);
                assert_eq!(app.settings.update_last_checked_ms, due);
            });

            clock.store(due + 3_600_000, Ordering::SeqCst);
            drive_app(&entity, cx);
            assert_eq!(transport.requests().len(), 1);
            clock.store(
                due + lapcraft_app::UPDATE_CHECK_INTERVAL_MS + 1,
                Ordering::SeqCst,
            );
            drive_app(&entity, cx);
            assert_eq!(transport.requests().len(), 2);
        });
    }

    #[test]
    fn update_prompt_blocks_palette_and_help_during_download() {
        let paths = temp_paths("update-block-download");
        let installed = paths.data_dir.join("LapCraft-Preview-x86_64.AppImage");
        fs::write(&installed, b"old-binary").unwrap();
        let transport = FakeUpdateTransport::new([
            FakeUpdateReply::ok(UPDATE_FEED_JSON),
            FakeUpdateReply::polling(UPDATE_BODY[..4].to_vec(), Some(UPDATE_BODY.len() as u64)),
        ]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let install_path = installed.clone();
        let services = update_services(paths.clone(), transport, build, move |_| {
            Ok(InstallPlan::LinuxAppImage {
                installed_path: install_path.clone(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            accept_update_for(&entity, cx);
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                cx.update(|window, cx| {
                    entity.update(cx, |app, cx| app.tick(window, cx));
                });
                let downloading = entity.read_with(cx, |app, _| {
                    matches!(
                        app.update_coordinator.status(),
                        UpdateStatus::Downloading { downloaded, .. } if *downloaded > 0
                    )
                });
                if downloading {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "download did not report progress"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            simulate_keys(cx, "secondary-k");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });
            simulate_keys(cx, "f1");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
                assert!(matches!(
                    app.update_coordinator.status(),
                    UpdateStatus::Downloading { .. }
                ));
            });
            simulate_keys(cx, "secondary-4");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.section, Section::Library);
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });
            cancel_update_for(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Idle);
            });
            let staging = update_staging_root(&paths);
            let deadline = Instant::now() + Duration::from_secs(3);
            while !no_update_partials(&staging) {
                assert!(Instant::now() < deadline, "partial file not cleaned");
                std::thread::sleep(Duration::from_millis(10));
            }
        });
    }

    #[test]
    fn update_prompt_stays_visible_during_install_and_ignores_dismiss() {
        let paths = temp_paths("update-block-install");
        let transport = FakeUpdateTransport::new([FakeUpdateReply::ok(UPDATE_FEED_JSON)]);
        let build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        let services = update_services(paths, transport, build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });
            entity.update(cx, |app, _| {
                assert!(app.update_coordinator.begin_download());
                assert!(app.update_coordinator.begin_install());
            });
            simulate_keys(cx, "secondary-k");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });
            simulate_keys(cx, "f1");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });
            simulate_keys(cx, "escape");
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
            });
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| app.open_overlay(Overlay::Help, window, cx));
            });
            entity.read_with(cx, |app, _| {
                assert_eq!(app.overlay, Some(Overlay::UpdatePrompt));
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Installing);
            });
        });
    }

    #[test]
    fn manual_update_check_preserves_save_failure_notice() {
        let paths = temp_paths("update-save-failure");
        let transport = FakeUpdateTransport::new([
            FakeUpdateReply::ok(UPDATE_FEED_JSON),
            FakeUpdateReply::ok(UPDATE_FEED_JSON),
        ]);
        let mut build = update_build(BuildChannel::Preview, UPDATE_FEED_URL, UPDATE_PUBLIC_KEY);
        build.version = "0.2.0";
        fs::remove_dir_all(&paths.config_dir).unwrap();
        fs::write(&paths.config_dir, b"not a directory").unwrap();
        let services = update_services(paths, transport.clone(), build, |_| {
            Ok(InstallPlan::PackageManagerOwned {
                manager: "AUR".to_owned(),
            })
        });
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            assert_eq!(transport.requests().len(), 1);
            entity.read_with(cx, |app, _| {
                assert!(app.notice.is_none());
            });
            entity.update(cx, |app, cx| app.check_for_updates_manual(cx));
            drive_app(&entity, cx);
            assert_eq!(transport.requests().len(), 2);
            entity.read_with(cx, |app, _| {
                let notice = app.notice.as_ref().expect("save failure notice");
                assert_eq!(notice.kind, NoticeKind::Error);
                assert!(notice.text.contains("Could not save settings"));
                assert!(!notice.text.contains("LapCraft is up to date"));
            });
        });
    }

    #[test]
    fn default_test_services_use_inert_update_environment() {
        let paths = temp_paths("update-test-isolation");
        let services = Arc::new(AppServices::new(
            paths,
            Arc::new(MemorySecretStore::new()),
            Arc::new(CaptureRuntime::new()),
            ActivationConfig::noop(),
            Arc::new(NoopStatusItem),
        ));
        assert_eq!(
            update_unavailable_reason(&services.update.build),
            Some(UpdateUnavailableReason::MissingSigningKey)
        );
        let request = UpdateRequest {
            url: UPDATE_FEED_URL.to_owned(),
            accept: "application/json",
        };
        let error = match services.update.transport.get(&request) {
            Ok(_) => panic!("default test update transport must stay inert"),
            Err(error) => error,
        };
        assert!(error.contains("disabled in tests"));
        with_update_app(services, |entity, cx| {
            drive_app(&entity, cx);
            entity.read_with(cx, |app, _| {
                assert!(app.notice.is_none());
                assert_eq!(app.overlay, None);
                assert_eq!(app.update_coordinator.status(), &UpdateStatus::Idle);
                assert_eq!(app.update_about_pill().0, "Unavailable");
            });
        });
    }

    fn phone_fixture() -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../lapcraft-media/tests/fixtures/color_bars_320x180_30fps.mp4")
    }

    fn staged_phone_clip(paths: &AppPaths) -> PathBuf {
        let incoming = paths.data_dir.join("incoming");
        fs::create_dir_all(&incoming).unwrap();
        let clip = incoming.join("phone.mp4");
        fs::copy(phone_fixture(), &clip).unwrap();
        clip
    }

    #[test]
    fn phone_clip_suggests_selected_lap_and_discards_staged_file() {
        let paths = temp_paths("phone-discard");
        save_lap(
            &paths,
            "lap-phone",
            "2026-12-20T10:00:00Z",
            90_000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let clip = staged_phone_clip(&paths);
        with_app(paths.clone(), |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.refresh_library();
                    app.library_selected = 0;
                    app.receive_phone_clip(clip.clone(), window, cx);
                    assert_eq!(app.overlay, Some(Overlay::ReceivedClip));
                    assert_eq!(app.received_clip_lap_id.as_deref(), Some("lap-phone"));
                    assert!(clip.is_file());
                });
            });
            simulate_keys(cx, "escape");
            let overlay = entity.read_with(cx, |app, _| app.overlay);
            assert_eq!(overlay, None);
        });
        assert!(!clip.exists());
    }

    #[test]
    fn phone_clip_attach_starts_import_and_cleans_staging_after_source_prepared() {
        let paths = temp_paths("phone-attach");
        save_lap(
            &paths,
            "lap-phone",
            "2026-12-20T10:00:00Z",
            90_000,
            "Suzuka Circuit",
            vec![sample_at(0, 10.0), sample_at(1000, 20.0)],
        );
        let clip = staged_phone_clip(&paths);
        with_app(paths.clone(), |entity, cx| {
            cx.update(|window, cx| {
                entity.update(cx, |app, cx| {
                    app.refresh_library();
                    app.library_selected = 0;
                    app.receive_phone_clip(clip.clone(), window, cx);
                    app.attach_received_clip("lap-phone", window, cx);
                    assert_eq!(app.overlay, None);
                    assert_eq!(
                        app.replay_screen
                            .as_ref()
                            .map(|screen| screen.lap_id.as_str()),
                        Some("lap-phone")
                    );
                    assert!(app.replay_job.is_some());
                });
            });
            let deadline = Instant::now() + Duration::from_secs(10);
            while clip.exists() && Instant::now() < deadline {
                drive_app(&entity, cx);
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!clip.exists());
        });
    }
}
