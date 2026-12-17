use nelroot::core::{
    service_manager::{ServiceRuntime, ServiceState},
    service_manifest::ServiceManifest,
};
use serde::Serialize;
use std::{collections::BTreeSet, env, fs};

const PREFIX: &str = "nexplay-";

#[derive(Debug, Serialize)]
pub struct Instance {
    pub name: String,
    pub status: String,
    pub architecture: String,
    pub r#type: String,
}

/// Owns NELRoot's in-process service supervisor for this provider.
///
/// The runtime deliberately accepts only a provider-local, validated manifest.
/// The gateway can select an instance name, but cannot send a guest command,
/// image, arguments, mounts, or environment variables.
pub struct ProviderRuntime {
    runtime: ServiceRuntime,
    image: String,
    manifest: ServiceManifest,
    service_name: String,
    registered: BTreeSet<String>,
    deleted: BTreeSet<String>,
}

impl ProviderRuntime {
    pub fn from_env() -> Result<Self, String> {
        let image = required("NEXPLAY_NELROOT_IMAGE")?;
        if !valid_image_name(&image) {
            return Err("NEXPLAY_NELROOT_IMAGE must be a registered NELRoot image name".into());
        }

        let manifest_path = required("NEXPLAY_NELROOT_MANIFEST")?;
        let contents = fs::read_to_string(&manifest_path)
            .map_err(|error| format!("cannot read NEXPLAY_NELROOT_MANIFEST: {error}"))?;
        let manifest = ServiceManifest::parse_toml(&contents)?;
        if manifest.services.len() != 1 {
            return Err("the NEXPLAY provider currently requires exactly one service in its NELRoot manifest".into());
        }
        let service_name = manifest.services[0].name.clone();

        Ok(Self {
            runtime: ServiceRuntime::new(),
            image,
            manifest,
            service_name,
            registered: BTreeSet::new(),
            deleted: BTreeSet::new(),
        })
    }

    pub fn list(&mut self) -> Result<Vec<Instance>, String> {
        let mut instances = Vec::new();
        for name in self.registered.iter().cloned().collect::<Vec<_>>() {
            if self.deleted.contains(&name) {
                continue;
            }
            let Some(status) = self.runtime.list(&name)?.into_iter().next() else {
                continue;
            };
            if status.state != ServiceState::Stopped {
                instances.push(to_instance(name, status.state));
            }
        }
        Ok(instances)
    }

    pub fn create(&mut self, suffix: &str) -> Result<Instance, String> {
        if !valid_suffix(suffix) {
            return Err("invalid NEXPLAY instance name".into());
        }
        let name = format!("{PREFIX}{suffix}");

        if !self.registered.contains(&name) {
            self.runtime.register_manifest(&name, &self.image, &self.manifest)?;
            self.registered.insert(name.clone());
        }

        self.deleted.remove(&name);
        let status = self.runtime.status(&name, &self.service_name)?;
        let status = if status.state == ServiceState::Running {
            status
        } else {
            self.runtime.start(&name, &self.service_name)?
        };

        Ok(to_instance(name, status.state))
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        let Some(suffix) = name.strip_prefix(PREFIX) else {
            return Err("invalid NEXPLAY instance name".into());
        };
        if !valid_suffix(suffix) || !self.registered.contains(name) {
            return Err("NEXPLAY instance not found".into());
        }

        let status = self.runtime.status(name, &self.service_name)?;
        if status.state == ServiceState::Running {
            self.runtime.stop(name, &self.service_name)?;
        }
        self.deleted.insert(name.to_owned());
        Ok(())
    }
}

fn required(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("missing required environment variable {name}"))
}

fn valid_image_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn valid_suffix(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

fn to_instance(name: String, state: ServiceState) -> Instance {
    Instance {
        name,
        status: format!("{state:?}").to_ascii_lowercase(),
        architecture: env::consts::ARCH.to_owned(),
        r#type: "nelroot-rootless".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_names_are_strictly_scoped() {
        assert!(valid_suffix("session-01"));
        assert!(!valid_suffix("../other"));
        assert!(!valid_suffix("Session"));
        assert!(!valid_suffix("-bad"));
        assert!(!valid_suffix("bad-"));
    }

    #[test]
    fn image_name_cannot_inject_a_path_or_argument() {
        assert!(valid_image_name("ubuntu_24_04"));
        assert!(!valid_image_name("../ubuntu"));
        assert!(!valid_image_name("ubuntu latest"));
    }
}
