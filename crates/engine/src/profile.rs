//! The single local Player profile: storage, schema version and atomic writes.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::career::{Career, CareerError};
use crate::input::{Bindings, SteeringCalibration};
use crate::records::Records;
use crate::teams::valid_team;

/// Schema version written to new Player profiles and understood by this build.
/// Version 2 added Time Trial records and Ghosts and the chosen team; version
/// 3 adds the active Career.
pub const PROFILE_SCHEMA_VERSION: u32 = 3;
pub const PROFILE_FILE_NAME: &str = "profile.json";
pub const MAX_NAME_CHARS: usize = 16;
/// Volume percentage of a new Player profile (moderate, about half).
pub const DEFAULT_VOLUME: u8 = 50;
/// Highest Volume percentage.
pub const MAX_VOLUME: u8 = 100;
/// Volume change per Settings key press, percent.
pub const VOLUME_STEP: u8 = 10;

/// The Player profile. One per installation, stored as JSON in the OS config directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub settings: Settings,
    /// Time Trial records and Ghosts, one best lap per circuit and Weather preset.
    #[serde(default)]
    pub records: Records,
    /// The active Career season, if one has been started.
    #[serde(default)]
    pub career: Option<Career>,
}

/// Player choices that persist between sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub bindings: Bindings,
    /// Which keys drive throttle, brake and steering in every session.
    pub driving_keys: DrivingKeys,
    /// Normal or Calm steering response for solo sessions.
    pub steering_response: SteeringResponse,
    pub camera: Camera,
    pub display_override: DisplayOverride,
    pub resolution_tier: ResolutionTier,
    /// Sound on/off.
    pub sound_on: bool,
    /// Volume percentage, 0 to 100.
    pub volume: u8,
    /// Chosen fictional team index (`crate::teams::TEAM_NAMES`).
    pub team: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            bindings: Bindings::default(),
            driving_keys: DrivingKeys::default(),
            steering_response: SteeringResponse::default(),
            camera: Camera::default(),
            display_override: DisplayOverride::default(),
            resolution_tier: ResolutionTier::default(),
            sound_on: true,
            volume: DEFAULT_VOLUME,
            team: 0,
        }
    }
}

/// Which keys drive the car: WASD with the scheme layout, or the Arrow layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrivingKeys {
    #[default]
    Wasd,
    Arrows,
}

impl DrivingKeys {
    pub const ALL: [DrivingKeys; 2] = [DrivingKeys::Wasd, DrivingKeys::Arrows];

    pub fn label(self) -> &'static str {
        match self {
            DrivingKeys::Wasd => "WASD",
            DrivingKeys::Arrows => "Arrows",
        }
    }

    pub fn next(self) -> Self {
        match self {
            DrivingKeys::Wasd => DrivingKeys::Arrows,
            DrivingKeys::Arrows => DrivingKeys::Wasd,
        }
    }
}

/// Player-facing steering response: Normal uses calibration X, Calm uses the
/// slower, lower-lock calibration Y. Calm is the default for new profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteeringResponse {
    Normal,
    #[default]
    Calm,
}

impl SteeringResponse {
    pub const ALL: [SteeringResponse; 2] = [SteeringResponse::Normal, SteeringResponse::Calm];

    pub fn label(self) -> &'static str {
        match self {
            SteeringResponse::Normal => "Normal",
            SteeringResponse::Calm => "Calm",
        }
    }

    pub fn next(self) -> Self {
        match self {
            SteeringResponse::Normal => SteeringResponse::Calm,
            SteeringResponse::Calm => SteeringResponse::Normal,
        }
    }

    /// Steering calibration used by solo sessions for this response.
    pub fn calibration(self) -> SteeringCalibration {
        match self {
            SteeringResponse::Normal => SteeringCalibration::X,
            SteeringResponse::Calm => SteeringCalibration::Y,
        }
    }
}

/// The 3D view cameras, cycled in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Camera {
    #[default]
    #[serde(rename = "chase")]
    Chase,
    #[serde(rename = "t_cam")]
    Tcam,
    #[serde(rename = "cockpit")]
    Cockpit,
}

impl Camera {
    pub const ALL: [Camera; 3] = [Camera::Chase, Camera::Tcam, Camera::Cockpit];

    pub fn label(self) -> &'static str {
        match self {
            Camera::Chase => "Chase camera",
            Camera::Tcam => "T-cam",
            Camera::Cockpit => "Cockpit camera",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Camera::Chase => Camera::Tcam,
            Camera::Tcam => Camera::Cockpit,
            Camera::Cockpit => Camera::Chase,
        }
    }
}

/// Whether the player lets 130R pick the display path or forces one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisplayOverride {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "3d_view")]
    ThreeD,
    /// The 3D view drawn in block characters, in any terminal.
    #[serde(rename = "3d_blocks")]
    Blocks,
    #[serde(rename = "textmode")]
    Textmode,
}

impl DisplayOverride {
    pub const ALL: [DisplayOverride; 4] = [
        DisplayOverride::Auto,
        DisplayOverride::ThreeD,
        DisplayOverride::Blocks,
        DisplayOverride::Textmode,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DisplayOverride::Auto => "Auto",
            DisplayOverride::ThreeD => "3D view",
            DisplayOverride::Blocks => "3D blocks",
            DisplayOverride::Textmode => "Textmode",
        }
    }

    pub fn next(self) -> Self {
        match self {
            DisplayOverride::Auto => DisplayOverride::ThreeD,
            DisplayOverride::ThreeD => DisplayOverride::Blocks,
            DisplayOverride::Blocks => DisplayOverride::Textmode,
            DisplayOverride::Textmode => DisplayOverride::Auto,
        }
    }
}

/// 3D view resolution tiers in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ResolutionTier {
    #[serde(rename = "640x360")]
    R360,
    #[default]
    #[serde(rename = "960x540")]
    R540,
    #[serde(rename = "1280x720")]
    R720,
}

impl ResolutionTier {
    pub const ALL: [ResolutionTier; 3] = [
        ResolutionTier::R360,
        ResolutionTier::R540,
        ResolutionTier::R720,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ResolutionTier::R360 => "640×360",
            ResolutionTier::R540 => "960×540",
            ResolutionTier::R720 => "1280×720",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ResolutionTier::R360 => ResolutionTier::R540,
            ResolutionTier::R540 => ResolutionTier::R720,
            ResolutionTier::R720 => ResolutionTier::R360,
        }
    }
}

/// Anything that stops a Player profile from loading or saving.
#[derive(Debug)]
pub enum ProfileError {
    Io {
        path: PathBuf,
        source: io::Error,
    },
    Invalid {
        path: PathBuf,
        message: String,
    },
    InvalidName,
    NewerSchema {
        path: PathBuf,
        found: u32,
        supported: u32,
    },
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProfileError::Io { path, source } => write!(
                f,
                "could not read or write the Player profile at {}: {source}",
                path.display()
            ),
            ProfileError::Invalid { path, message } => write!(
                f,
                "the Player profile at {} is not valid: {message}",
                path.display()
            ),
            ProfileError::InvalidName => {
                f.write_str("the Player name must be 1-16 printable characters")
            }
            ProfileError::NewerSchema {
                path,
                found,
                supported,
            } => write!(
                f,
                "the Player profile at {} uses schema version {found}, newer than the supported version {supported}. It was left unchanged. Update 130R to use this Player profile.",
                path.display()
            ),
        }
    }
}

impl std::error::Error for ProfileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ProfileError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Trims `input` and checks it is 1 to 16 printable characters.
pub fn validate_name(input: &str) -> Result<String, ProfileError> {
    let name = input.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(ProfileError::InvalidName);
    }
    Ok(name.to_string())
}

/// Location of the Player profile file inside `dir`.
pub fn profile_path(dir: &Path) -> PathBuf {
    dir.join(PROFILE_FILE_NAME)
}

/// Reads the environment setting `name` (`130R_...`). Shells cannot export
/// names that start with a digit, so the same name starting with `R130_`
/// works too; the original wins.
pub fn env_setting(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).or_else(|| {
        let rest = name.strip_prefix("130R_")?;
        std::env::var_os(format!("R130_{rest}"))
    })
}

/// [`env_setting`] as text; `None` when it is not valid Unicode.
pub fn env_text(name: &str) -> Option<String> {
    env_setting(name)?.into_string().ok()
}

/// The directory that holds the Player profile: `130R_CONFIG_DIR` when set
/// (used by tests), otherwise the state folder: `$XDG_STATE_HOME/130r`, by
/// default `~/.local/state/130r`, and `%LOCALAPPDATA%\\130r` on Windows.
pub fn default_config_dir() -> PathBuf {
    chosen_config_dir().unwrap_or_else(|| platform_state_dir().join("130r"))
}

fn chosen_config_dir() -> Option<PathBuf> {
    env_setting("130R_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
}

/// Copies the Player profile that versions before the state folder kept in the
/// OS config directory, once: only while the state folder has none. The old
/// file stays where it is.
pub fn adopt_old_profile() -> io::Result<bool> {
    if chosen_config_dir().is_some() {
        return Ok(false);
    }
    copy_profile(&platform_config_dir().join("130r"), &default_config_dir())
}

/// Copies the profile file from `old` to `new` unless `new` has one.
pub fn copy_profile(old: &Path, new: &Path) -> io::Result<bool> {
    let (from, to) = (profile_path(old), profile_path(new));
    if to.exists() || !from.is_file() {
        return Ok(false);
    }
    fs::create_dir_all(new)?;
    fs::copy(from, to)?;
    Ok(true)
}

#[cfg(not(windows))]
fn platform_state_dir() -> PathBuf {
    match std::env::var_os("XDG_STATE_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home_dir().join(".local/state"),
    }
}

#[cfg(windows)]
fn platform_state_dir() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home_dir().join("AppData").join("Local"),
    }
}

#[cfg(target_os = "macos")]
fn platform_config_dir() -> PathBuf {
    home_dir().join("Library/Application Support")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_config_dir() -> PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home_dir().join(".config"),
    }
}

#[cfg(target_os = "windows")]
fn platform_config_dir() -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home_dir().join("AppData").join("Roaming"),
    }
}

#[cfg(not(any(unix, windows)))]
fn platform_config_dir() -> PathBuf {
    PathBuf::from(".")
}

#[cfg(not(target_os = "windows"))]
fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
}

#[derive(Deserialize)]
struct SchemaHeader {
    schema_version: u32,
}

fn read_schema(path: &Path, bytes: &[u8]) -> Result<u32, ProfileError> {
    let header: SchemaHeader =
        serde_json::from_slice(bytes).map_err(|err| ProfileError::Invalid {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
    Ok(header.schema_version)
}

/// Rejects a Volume percentage outside 0 to 100.
fn check_volume(path: &Path, volume: u8) -> Result<(), ProfileError> {
    if volume > MAX_VOLUME {
        return Err(ProfileError::Invalid {
            path: path.to_path_buf(),
            message: format!("settings.volume {volume} is outside 0-{MAX_VOLUME}"),
        });
    }
    Ok(())
}

/// Rejects a team index that does not name one of the ten fictional teams.
fn check_team(path: &Path, team: u8) -> Result<(), ProfileError> {
    if !valid_team(team) {
        return Err(ProfileError::Invalid {
            path: path.to_path_buf(),
            message: format!("settings.team {team} is not a known team"),
        });
    }
    Ok(())
}

fn check_records(path: &Path, records: &Records) -> Result<(), ProfileError> {
    records.validate().map_err(|message| ProfileError::Invalid {
        path: path.to_path_buf(),
        message,
    })
}

fn check_career(path: &Path, career: &Option<Career>) -> Result<(), ProfileError> {
    if let Some(career) = career {
        career.validate().map_err(|message| ProfileError::Invalid {
            path: path.to_path_buf(),
            message,
        })?;
    }
    Ok(())
}

fn check_schema(path: &Path, found: u32) -> Result<(), ProfileError> {
    if found > PROFILE_SCHEMA_VERSION {
        return Err(ProfileError::NewerSchema {
            path: path.to_path_buf(),
            found,
            supported: PROFILE_SCHEMA_VERSION,
        });
    }
    if found < 1 {
        return Err(ProfileError::Invalid {
            path: path.to_path_buf(),
            message: format!("unsupported schema version {found}"),
        });
    }
    Ok(())
}

impl Profile {
    /// A new Player profile with the current schema version and default settings.
    pub fn new(name: &str) -> Result<Self, ProfileError> {
        Ok(Self {
            schema_version: PROFILE_SCHEMA_VERSION,
            name: validate_name(name)?,
            settings: Settings::default(),
            records: Records::default(),
            career: None,
        })
    }

    /// Starts a Career in this Player profile. An active Career is never
    /// overwritten unless `confirm_overwrite` is true; returns
    /// `CareerError::ActiveCareerExists` and leaves the active Career alone
    /// otherwise. The caller saves the profile.
    pub fn start_career(
        &mut self,
        career: Career,
        confirm_overwrite: bool,
    ) -> Result<(), CareerError> {
        if self.career.is_some() && !confirm_overwrite {
            return Err(CareerError::ActiveCareerExists);
        }
        career.validate().map_err(CareerError::Invalid)?;
        self.career = Some(career);
        Ok(())
    }

    /// Changes the name after checking it is 1 to 16 printable characters.
    pub fn rename(&mut self, name: &str) -> Result<(), ProfileError> {
        self.name = validate_name(name)?;
        Ok(())
    }

    /// Loads the Player profile from `dir`. `Ok(None)` means first run: no file yet.
    pub fn load_from_dir(dir: &Path) -> Result<Option<Profile>, ProfileError> {
        let path = profile_path(dir);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(ProfileError::Io { path, source }),
        };
        let version = read_schema(&path, &bytes)?;
        check_schema(&path, version)?;
        let mut profile: Profile =
            serde_json::from_slice(&bytes).map_err(|err| ProfileError::Invalid {
                path: path.clone(),
                message: err.to_string(),
            })?;
        validate_name(&profile.name)?;
        // Older builds lack newly added action bindings; fill only actions
        // that have a default in that layout and keep every custom key.
        profile.settings.bindings.fill_missing_defaults();
        check_volume(&path, profile.settings.volume)?;
        check_team(&path, profile.settings.team)?;
        check_records(&path, &profile.records)?;
        check_career(&path, &profile.career)?;
        // An older profile (schema versions 1 and 2, without records or the
        // active Career) loads and is upgraded in memory; the next save writes
        // the current schema.
        if profile.schema_version < PROFILE_SCHEMA_VERSION {
            profile.schema_version = PROFILE_SCHEMA_VERSION;
        }
        Ok(Some(profile))
    }

    /// Saves the Player profile atomically: write a temporary file in the same
    /// directory, flush it, then rename it over the profile file. A profile
    /// file with a newer schema version is never overwritten.
    pub fn save_to_dir(&self, dir: &Path) -> Result<(), ProfileError> {
        let path = profile_path(dir);
        if self.schema_version != PROFILE_SCHEMA_VERSION {
            if self.schema_version > PROFILE_SCHEMA_VERSION {
                return Err(ProfileError::NewerSchema {
                    path,
                    found: self.schema_version,
                    supported: PROFILE_SCHEMA_VERSION,
                });
            }
            return Err(ProfileError::Invalid {
                path,
                message: format!("unsupported schema version {}", self.schema_version),
            });
        }
        validate_name(&self.name)?;
        check_volume(&path, self.settings.volume)?;
        check_team(&path, self.settings.team)?;
        check_records(&path, &self.records)?;
        check_career(&path, &self.career)?;

        match fs::read(&path) {
            Ok(existing) => {
                let version = read_schema(&path, &existing)?;
                check_schema(&path, version)?;
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(ProfileError::Io { path, source }),
        }

        let mut bytes = serde_json::to_vec_pretty(self).map_err(|err| ProfileError::Invalid {
            path: path.clone(),
            message: err.to_string(),
        })?;
        bytes.push(b'\n');

        fs::create_dir_all(dir).map_err(|source| ProfileError::Io {
            path: path.clone(),
            source,
        })?;
        let temp_path = dir.join(format!("{PROFILE_FILE_NAME}.tmp"));
        let write = || -> io::Result<()> {
            let mut file = File::create(&temp_path)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp_path, &path)
        };
        if let Err(source) = write() {
            let _ = fs::remove_file(&temp_path);
            return Err(ProfileError::Io { path, source });
        }
        Ok(())
    }
}
