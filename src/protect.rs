//! Tells whether deleting a file is dangerous because Windows or an installed program relies on it.

use std::path::{Component, Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Deleting it may break a program or lose its data.
    Warning,
    /// Deleting it may break Windows itself.
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Risk {
    pub level: Level,
    /// Explanation shown to the user (Portuguese, like the rest of the UI).
    pub reason: &'static str,
}

fn critical(reason: &'static str) -> Option<Risk> {
    Some(Risk { level: Level::Critical, reason })
}

fn warning(reason: &'static str) -> Option<Risk> {
    Some(Risk { level: Level::Warning, reason })
}

/// `system_root` is treated like a drive root (the tests use it to fake `C:\`).
pub fn assess(path: &Path, system_root: Option<&Path>) -> Option<Risk> {
    let relative = system_root.and_then(|r| path.strip_prefix(r).ok()).unwrap_or(path);
    // lower-case folder and file names below the drive root
    let parts: Vec<String> = relative
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    let name = parts.last()?.as_str();
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);

    if parts.len() == 1 {
        match name {
            "pagefile.sys" | "swapfile.sys" => return critical("Memória virtual do Windows"),
            "hiberfil.sys" => return critical("Arquivo de hibernação do Windows"),
            "bootmgr" | "bootnxt" => return critical("Inicialização do Windows"),
            _ => {}
        }
    }
    if parts.len() > 1 {
        match parts[0].as_str() {
            "windows" => return critical("Arquivo do próprio Windows"),
            "boot" | "efi" | "recovery" | "system volume information" => {
                return critical("Inicialização e recuperação do Windows")
            }
            "program files" | "program files (x86)" => return warning("Faz parte de um programa instalado"),
            "programdata" => return warning("Dados usados por programas instalados"),
            _ => {}
        }
    }
    if name.starts_with("ntuser.dat") || name.starts_with("usrclass.dat") {
        return critical("Registro do Windows do seu usuário");
    }
    if matches!(ext, "vhd" | "vhdx" | "vmdk" | "vdi") {
        return warning("Disco virtual (Docker, WSL ou máquina virtual)");
    }
    if let Some(i) = parts.iter().position(|p| p == "appdata") {
        let temporary = parts.get(i + 1..i + 3).is_some_and(|p| p[0] == "local" && p[1] == "temp");
        if !temporary {
            return warning("Dados de um aplicativo");
        }
    }
    if matches!(ext, "sys" | "dll" | "drv") {
        return warning("Componente usado por programas ou drivers");
    }
    None
}
