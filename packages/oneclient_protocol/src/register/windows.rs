use std::path::Path;

use anyhow::Result;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

use super::registry::{read_string, write_string};
use crate::SCHEME;

/// File type, its class and what Explorer calls it. The uninstaller knows these names as well
const PACKS: [(&str, &str, &str); 2] = [
    (".sc", "SnowballClient.sc", "Snowball pack"),
    (".mrpack", "SnowballClient.mrpack", "Minecraft modpack"),
];
const PACK_BEFORE: &str = "SnowballClient.previous";

fn root_key() -> String {
    format!(r"Software\Classes\{SCHEME}")
}

fn command_key() -> String {
    format!(r"{}\shell\open\command", root_key())
}

pub fn register(exe: &Path) -> Result<()> {
    let exe = exe.display().to_string();
    let command = format!("\"{exe}\" \"%1\"");

    if read_string(&command_key(), None).as_deref() == Some(command.as_str()) {
        return Ok(());
    }

    let root = root_key();
    write_string(&root, None, &format!("URL:{SCHEME} Protocol"))?;
    write_string(&root, Some("URL Protocol"), "")?;
    write_string(&format!(r"{root}\DefaultIcon"), None, &format!("{exe},0"))?;
    write_string(&command_key(), None, &command)?;

    tracing::info!(scheme = SCHEME, "registered the url scheme");
    Ok(())
}

pub fn register_packs(classes: &str, exe: &Path) -> Result<()> {
    let exe = exe.display().to_string();
    let mut changed = false;
    for (extension, class, name) in PACKS {
        changed |= register_pack(classes, &exe, extension, class, name)?;
    }
    if changed {
        // Explorer keeps the old icon and app until it is told
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        tracing::info!("pack files open with this launcher now");
    }
    Ok(())
}

fn register_pack(
    classes: &str,
    exe: &str,
    extension: &str,
    class_name: &str,
    name: &str,
) -> Result<bool> {
    let command = format!("\"{exe}\" \"%1\"");
    let class = format!(r"{classes}\{class_name}");
    let command_key = format!(r"{class}\shell\open\command");
    let extension = format!(r"{classes}\{extension}");
    let current = read_string(&extension, None).filter(|class| !class.is_empty());

    let known = read_string(&command_key, None).as_deref() == Some(command.as_str());
    let opens = current.as_deref() == Some(class_name);
    if known && opens {
        return Ok(false);
    }

    write_string(&class, None, name)?;
    write_string(&format!(r"{class}\DefaultIcon"), None, &format!("{exe},0"))?;
    write_string(&command_key, None, &command)?;
    write_string(
        &format!(r"{extension}\OpenWithProgids"),
        Some(class_name),
        "",
    )?;
    if !opens {
        write_string(&extension, Some(PACK_BEFORE), &current.unwrap_or_default())?;
        write_string(&extension, None, class_name)?;
    }
    Ok(true)
}

pub fn is_registered() -> bool {
    read_string(&command_key(), None).is_some_and(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
    use windows::core::HSTRING;

    use super::*;

    /// A branch of the registry that nothing reads, gone again after the test
    struct Classes(String);

    impl Drop for Classes {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.as_str())) };
        }
    }

    #[test]
    fn packs_move_over_and_the_app_before_is_remembered() {
        let classes = Classes(format!(
            r"Software\SnowballClientTest-{}",
            std::process::id()
        ));
        let root = classes.0.as_str();
        let command =
            |class: &str| read_string(&format!(r"{root}\{class}\shell\open\command"), None);
        // Another app opens them so far: SuperCollider's classes end in .sc as well
        for (extension, ..) in PACKS {
            write_string(&format!(r"{root}\{extension}"), None, "before").unwrap();
        }

        register_packs(root, Path::new(r"C:\Snow ball\a.exe")).unwrap();
        for (extension, class, name) in PACKS {
            assert_eq!(command(class).unwrap(), "\"C:\\Snow ball\\a.exe\" \"%1\"");
            assert_eq!(
                read_string(&format!(r"{root}\{extension}"), None).unwrap(),
                class
            );
            assert_eq!(
                read_string(&format!(r"{root}\{class}"), None).unwrap(),
                name
            );
        }

        // A launcher that moved keeps what was there before Snowball, not Snowball itself
        register_packs(root, Path::new(r"D:\b.exe")).unwrap();
        for (extension, class, _) in PACKS {
            assert_eq!(command(class).unwrap(), "\"D:\\b.exe\" \"%1\"");
            assert_eq!(
                read_string(&format!(r"{root}\{extension}"), Some(PACK_BEFORE)).unwrap(),
                "before"
            );
        }
    }
}
