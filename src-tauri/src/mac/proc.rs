//! Process facts from libproc. A session's "window" is (terminal app pid, controlling tty device), because
//! a tab has a tty while macOS windows have no id a hook process could look up.
use crate::hook_cli::{ancestry, Proc};
use std::path::{Path, PathBuf};

const PROC_PIDT_SHORTBSDINFO: i32 = 13;
/// Readable for every process, including root's `login` between Terminal and the shell.
#[repr(C)]
struct ShortInfo { pid: u32, ppid: u32, pgid: u32, status: u32, comm: [u8; 16], flags: u32, uid: u32, gid: u32, ruid: u32, rgid: u32, svuid: u32, svgid: u32, reserved: u32 }

unsafe fn pidinfo<T>(pid: u32, flavor: i32) -> Option<T> {
    let mut v: T = std::mem::zeroed();
    let size = std::mem::size_of::<T>() as i32;
    (libc::proc_pidinfo(pid as i32, flavor, 0, &mut v as *mut T as *mut _, size) == size).then_some(v)
}
fn bsd(pid: u32) -> Option<libc::proc_bsdinfo> { unsafe { pidinfo(pid, libc::PROC_PIDTBSDINFO) } }

/// Start time as Unix ms; None once the process is gone (or belongs to another user).
pub fn created_ms(pid: u32) -> Option<u64> { bsd(pid).map(|b| b.pbi_start_tvsec * 1000 + b.pbi_start_tvusec / 1000) }

pub fn path(pid: u32) -> Option<PathBuf> {
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let n = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr() as *mut _, buf.len() as u32) };
    (n > 0).then(|| PathBuf::from(String::from_utf8_lossy(&buf[..n as usize]).into_owned()))
}

/// Claude Code's binary is named after its version (`…/claude/versions/2.1.347`).
fn name_of(path: Option<&Path>, comm: &str) -> String {
    match path {
        Some(p) if p.parent().is_some_and(|d| d.ends_with("claude/versions")) => "claude".into(),
        Some(p) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        None => comm.into(),
    }
}

pub fn processes() -> Vec<Proc> {
    let mut pids = vec![0i32; 8192];
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr() as *mut _, (pids.len() * 4) as i32) };
    pids.truncate(n.max(0) as usize);
    pids.into_iter().filter(|p| *p > 1).filter_map(|pid| {
        let i: ShortInfo = unsafe { pidinfo(pid as u32, PROC_PIDT_SHORTBSDINFO)? };
        let end = i.comm.iter().position(|b| *b == 0).unwrap_or(16);
        Some(Proc { pid: i.pid, ppid: i.ppid, name: name_of(path(i.pid).as_deref(), &String::from_utf8_lossy(&i.comm[..end])) })
    }).collect()
}

/// `/Applications/X.app` for a path inside it; the outermost bundle, so helpers map to their app.
pub fn bundle(path: &Path) -> Option<PathBuf> {
    path.ancestors().filter(|p| p.extension().is_some_and(|e| e == "app")).last().map(Path::to_path_buf)
}

/// No separate window list: `console_owner_of` already names the app and the tab.
pub fn windows() -> Vec<(isize, u32)> { vec![] }
pub fn console_owner() -> Option<(isize, u32)> { console_owner_of(std::process::id()) }

/// (tty device, app pid) of the app `target` runs in. Without a tty the id is the negated app pid.
pub fn console_owner_of(target: u32) -> Option<(isize, u32)> {
    let chain = ancestry(&processes(), target);
    // the farthest ancestor in an .app: VS Code's shell hangs off a helper, and Claude Code itself can be a bundle
    let app = chain.iter().rev().find(|p| path(p.pid).is_some_and(|f| bundle(&f).is_some()))?.pid;
    // hooks may run detached from the terminal, so take the nearest ancestor that has a tty
    let tty = chain.iter().filter_map(|p| bsd(p.pid)).map(|b| b.e_tdev).find(|d| *d != 0 && *d != u32::MAX);
    Some((tty.map_or(-(app as isize), |d| d as isize), app))
}

/// `/dev/ttys003` for a tty device number.
pub fn tty_path(dev: i64) -> Option<String> {
    if dev <= 0 { return None; }
    let name = unsafe { libc::devname(dev as libc::dev_t, libc::S_IFCHR) };
    if name.is_null() { return None; }
    Some(format!("/dev/{}", unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy()))
}

pub fn process_cwd(pid: u32) -> Option<String> {
    let v: libc::proc_vnodepathinfo = unsafe { pidinfo(pid, libc::PROC_PIDVNODEPATHINFO)? };
    let p = unsafe { std::ffi::CStr::from_ptr(v.pvi_cdir.vip_path.as_ptr() as *const _) }.to_string_lossy().into_owned();
    (!p.is_empty()).then_some(p)
}

/// Working folder of the agent on a tty (its process keeps the launch folder even after a `cd`).
pub fn tty_cwd(dev: i64) -> Option<PathBuf> {
    processes().iter().filter(|p| matches!(p.name.as_str(), "claude" | "codex" | "node"))
        .find(|p| bsd(p.pid).is_some_and(|b| b.e_tdev as i64 == dev))
        .and_then(|p| process_cwd(p.pid)).map(PathBuf::from)
}

/// False when another instance holds the lock. The file is leaked on purpose: the lock lives as long as the process.
pub fn single_instance() -> bool {
    let dir = crate::config::dir();
    let _ = std::fs::create_dir_all(&dir);
    let Ok(f) = std::fs::File::create(dir.join("lock")) else { return true };
    let free = f.try_lock().is_ok();
    std::mem::forget(f);
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_process_is_visible_with_parent_cwd_and_start_time() {
        let me = std::process::id();
        let procs = processes();
        assert!(ancestry(&procs, me).len() > 1);
        assert_eq!(process_cwd(me).map(PathBuf::from), std::env::current_dir().ok());
        assert!(created_ms(me).is_some_and(|t| crate::core::now_ms().abs_diff(t) < 600_000));
        assert_eq!(created_ms(u32::MAX >> 1), None);
    }

    #[test]
    fn helper_maps_to_outer_app_and_versioned_binary_to_claude() {
        let helper = Path::new("/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper");
        assert_eq!(bundle(helper), Some("/Applications/Visual Studio Code.app".into()));
        assert_eq!(bundle(Path::new("/bin/zsh")), None);
        assert_eq!(name_of(Some(Path::new("/Users/x/.local/share/claude/versions/2.1.347")), "2.1.347"), "claude");
        assert_eq!(name_of(None, "login"), "login");
    }
}
