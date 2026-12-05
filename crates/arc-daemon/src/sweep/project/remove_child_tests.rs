use super::super::{
    hold::{Hook, BEFORE_UNLINK},
    sys::BoundDir,
    vault::Staged,
    Hooks,
};
use super::{
    candidate, child_watchdog, inert, ino, instrumentation,
    races::{deleting_row, staged_path},
    remove_at_barrier, with_hooks, GroupIdentity, Removal, TempDir, ANY_MTIME,
};
use crate::sweep::project::recover;
use arc_storage::gc_ledger::RecoveryVerdict;
use std::{
    cell::{Cell, RefCell},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    mem,
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        unix::{fs::MetadataExt, net::UnixStream},
    },
    path::Path,
    process::{Command, Stdio},
    rc::Rc,
};

pub(super) fn fixture_command(test: &str, home: &Path) -> Command {
    fixture_command_in(module_path!(), test, home)
}

/// Re-run the current test binary as a fixture child for `test` in `module`.
///
/// The child's libtest stdout (its own `running 1 test` header and summary)
/// is discarded by default so it never interleaves with the parent harness
/// output that coverage receipts parse. Callers needing stdout can override.
pub(super) fn fixture_command_in(module: &str, test: &str, home: &Path) -> Command {
    let (_, module) = module.split_once("::").unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .current_dir(home)
        .stdout(Stdio::null())
        .args(["--exact", &format!("{module}::{test}"), "--nocapture"]);
    instrumentation::forward(&mut command);
    command
}

const DONOR_PATH: &str = "ARC_TEST_SWEEP_DONOR_PATH";

fn send_descriptor(relay: i32, file: &File) {
    let mut bytes = 1_u32.to_be_bytes();
    let mut data = libc::iovec {
        iov_base: bytes.as_mut_ptr().cast(),
        iov_len: bytes.len(),
    };
    let mut control = [0_usize; 8];
    let length = mem::size_of::<libc::c_int>() as libc::c_uint;
    // SAFETY: msg_iov and msg_control point to live, suitably aligned buffers.
    unsafe {
        let mut message: libc::msghdr = mem::zeroed();
        message.msg_iov = &mut data;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = libc::CMSG_SPACE(length);
        let header = libc::CMSG_FIRSTHDR(&message);
        assert!(!header.is_null());
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(length);
        libc::CMSG_DATA(header)
            .cast::<libc::c_int>()
            .write_unaligned(file.as_raw_fd());
        assert_eq!(libc::sendmsg(relay, &message, 0), bytes.len() as isize);
    }
}

fn donor(path: &Path) {
    let mut control = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().unwrap());
    let relay = io::stderr();
    let file = OpenOptions::new().append(true).open(path).unwrap();
    control.write_all(b"r").unwrap();
    let mut byte = [0];
    control.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"q");
    send_descriptor(relay.as_raw_fd(), &file);
    drop(file);
    control.write_all(b"c").unwrap();
    control.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"x");
}

/// A donor child that opens `file` for append and, once asked, sends that
/// descriptor over `relay` and closes its own copy. Both sockets carry the
/// watchdog timeout; the child is guarded on every exit path.
struct Donor {
    control: UnixStream,
    relay: UnixStream,
    child: child_watchdog::Owned,
}

impl Donor {
    fn start(test: &str, dir: &TempDir, file: &Path) -> Self {
        let (control, child_control) = UnixStream::pair().unwrap();
        let (relay, child_relay) = UnixStream::pair().unwrap();
        for stream in [&control, &child_control, &relay, &child_relay] {
            stream
                .set_read_timeout(Some(child_watchdog::WATCHDOG))
                .unwrap();
            stream
                .set_write_timeout(Some(child_watchdog::WATCHDOG))
                .unwrap();
        }
        let mut command = fixture_command(test, dir.0.parent().unwrap());
        command
            .env(DONOR_PATH, file)
            .stdin(Stdio::from(OwnedFd::from(child_control)))
            .stdout(Stdio::null())
            .stderr(Stdio::from(OwnedFd::from(child_relay)));
        let child = child_watchdog::Owned::spawn(&mut command).unwrap();
        drop(command);
        let mut byte = [0];
        (&control).read_exact(&mut byte).unwrap();
        assert_eq!(&byte, b"r");
        Self {
            control,
            relay,
            child,
        }
    }

    /// After both processes are listed: the descriptor leaves the donor's
    /// table and waits in the socket queue, outside either fd table.
    fn hand_over(control: &UnixStream) {
        let mut control = control;
        control.write_all(b"q").unwrap();
        let mut ack = [0];
        control.read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"c");
    }

    /// Receive the transferred descriptor while the donor is still alive.
    fn receive(relay: &UnixStream, child: &mut child_watchdog::Owned) -> io::Result<File> {
        relay.set_nonblocking(true)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let fd = runtime.block_on(async {
            let relay = tokio::net::UnixStream::from_std(relay.try_clone()?).unwrap();
            let end = tokio::time::Instant::now() + child_watchdog::WATCHDOG;
            let (length, fd) = crate::transport::read_header_with_peer(&relay, end)
                .await
                .unwrap();
            assert_eq!(length, 1);
            Ok::<_, io::Error>(fd.unwrap())
        })?;
        assert!(child.child.try_wait()?.is_none());
        Ok(File::from(fd))
    }

    fn finish(mut self) {
        (&self.control).write_all(b"x").unwrap();
        assert!(self.child.wait("descriptor donor").unwrap().success());
    }
}

#[test]
fn transferred_descriptor_after_process_checks_blocks_the_kernel_unlink() {
    if let Some(path) = std::env::var_os(DONOR_PATH) {
        return donor(Path::new(&path));
    }
    let dir = TempDir::new("descriptor-transfer");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    fs::write(&file, b"before").unwrap();
    let mut donor = Donor::start(
        stringify!(transferred_descriptor_after_process_checks_blocks_the_kernel_unlink),
        &dir,
        &file,
    );

    let mut received = None;
    let result = with_hooks(
        &identity,
        ANY_MTIME,
        Hooks {
            before_start: &mut inert,
            barrier: &mut inert,
            before_detach: &mut inert,
            before_purge: &mut inert,
            after_listing: &mut || Donor::hand_over(&donor.control),
            after_checks: &mut || {
                received = Some(Donor::receive(&donor.relay, &mut donor.child)?);
                Ok(())
            },
        },
    );
    assert_eq!(
        result,
        Removal::Failed {
            code: "STAGED_IN_USE",
            reclaimed: 0
        }
    );
    let mut writer = received.expect("descriptor received after process checks");
    writer.write_all(b" edited").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"before edited");
    assert!(!staged_path(&dir, &identity).exists());
    donor.finish();
}

type Slot = std::thread::LocalKey<Hook>;

/// Clears a test-only leaf hook on every exit path.
pub(super) struct UnlinkHook(&'static Slot);
impl UnlinkHook {
    pub(super) fn install(hook: Box<dyn FnMut()>) -> Self {
        Self::at(&BEFORE_UNLINK, hook)
    }
    pub(super) fn at(slot: &'static Slot, hook: Box<dyn FnMut()>) -> Self {
        slot.with(|slot| *slot.borrow_mut() = Some(hook));
        Self(slot)
    }
}
impl Drop for UnlinkHook {
    fn drop(&mut self) {
        self.0.with(|slot| slot.borrow_mut().take());
    }
}

#[test]
fn transferred_descriptor_written_and_closed_before_unlink_keeps_the_bytes() {
    if let Some(path) = std::env::var_os(DONOR_PATH) {
        return donor(Path::new(&path));
    }
    let dir = TempDir::new("descriptor-rewrite");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    fs::write(&file, b"before").unwrap();
    let inode = ino(&file);
    let mut donor = Donor::start(
        stringify!(transferred_descriptor_written_and_closed_before_unlink_keeps_the_bytes),
        &dir,
        &file,
    );
    let writer = Rc::new(RefCell::new(None::<File>));
    let wrote = Rc::new(Cell::new(false));
    // The writer obtains the descriptor after every process check, then
    // writes and closes it after the purge's final metadata check, leaving
    // an idle vnode at the unlink.
    let _hook = UnlinkHook::install(Box::new({
        let (writer, wrote) = (Rc::clone(&writer), Rc::clone(&wrote));
        move || {
            if let Some(mut writer) = writer.borrow_mut().take() {
                writer.write_all(b" rewritten").unwrap();
                wrote.set(true);
            }
        }
    }));
    let result = with_hooks(
        &identity,
        ANY_MTIME,
        Hooks {
            before_start: &mut inert,
            barrier: &mut inert,
            before_detach: &mut inert,
            before_purge: &mut inert,
            after_listing: &mut || Donor::hand_over(&donor.control),
            after_checks: &mut || {
                *writer.borrow_mut() = Some(Donor::receive(&donor.relay, &mut donor.child)?);
                Ok(())
            },
        },
    );
    assert!(wrote.get(), "the writer ran between validation and unlink");
    assert_eq!(result, Removal::Changed(0));
    assert_eq!(fs::read(&file).unwrap(), b"before rewritten");
    assert_eq!(ino(&file), inode, "the original file is restored");
    assert_eq!(fs::symlink_metadata(&file).unwrap().nlink(), 1);
    assert!(!staged_path(&dir, &identity).exists());
    donor.finish();
}

#[test]
fn a_closed_replacement_substituted_after_the_inode_check_survives() {
    let dir = TempDir::new("leaf-replacement");
    let (identity, member) = candidate(&dir);
    // `a.o` sorts first and is removed before the substitution.
    fs::write(member.join("a.o"), [7; 8192]).unwrap();
    let freed = fs::symlink_metadata(member.join("a.o")).unwrap().blocks() * 512;
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let payload = staged_path(&dir, &identity).join("payload");
    let calls = Rc::new(Cell::new(0_u32));
    let replacement = Rc::new(Cell::new(None::<u64>));
    // At the second leaf, after its recorded inode passed the final checks,
    // a writer with directory access swaps in a closed replacement.
    let _hook = UnlinkHook::install(Box::new({
        let (calls, replacement) = (Rc::clone(&calls), Rc::clone(&replacement));
        move || {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                let incoming = payload.join("incoming.o");
                fs::write(&incoming, b"replacement").unwrap();
                replacement.set(Some(ino(&incoming)));
                fs::rename(&incoming, payload.join("artifact.o")).unwrap();
            }
        }
    }));
    let result = remove_at_barrier(&identity, &mut inert);
    let inode = replacement
        .get()
        .expect("replacement substituted at the hook");
    assert_eq!(calls.get(), 2);
    // Only the verified removal of `a.o` is charged.
    assert_eq!(result, Removal::Changed(freed));
    let file = member.join("artifact.o");
    assert_eq!(fs::read(&file).unwrap(), b"replacement");
    assert_eq!(ino(&file), inode, "the replacement inode survives");
    assert_eq!(fs::symlink_metadata(&file).unwrap().nlink(), 1);
    assert!(!member.join("a.o").exists());
    assert!(!staged_path(&dir, &identity).exists());
}

const STAGE_IDENTITY: &str = "ARC_TEST_SWEEP_STAGE_IDENTITY";
pub(super) const VERIFY_RESTART: &str = "ARC_TEST_SWEEP_VERIFY_RESTART";
pub(super) const INTERRUPTED: i32 = 37;

#[test]
fn a_durable_detach_survives_process_exit_and_restart_reconciliation() {
    if let Ok(encoded) = std::env::var(STAGE_IDENTITY) {
        let identity = GroupIdentity::decode(&encoded).unwrap();
        if std::env::var_os(VERIFY_RESTART).is_some() {
            assert_eq!(
                recover::verdict(&deleting_row(&identity)),
                RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
            );
            return;
        }
        let path = Path::new(&identity.root.path);
        let root = BoundDir::open(path).unwrap();
        let mut stage = Staged::create(
            &root,
            BoundDir::open(path).unwrap(),
            c"target".into(),
            &identity.members[0],
        )
        .unwrap_or_else(|_| panic!("create durable stage"));
        stage.detach().unwrap_or_else(|_| panic!("detach member"));
        stage
            .sync_detach()
            .unwrap_or_else(|_| panic!("sync detached member"));
        std::process::exit(INTERRUPTED);
    }

    let dir = TempDir::new("durable-restart");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"recoverable").unwrap();
    let mut command = fixture_command(
        stringify!(a_durable_detach_survives_process_exit_and_restart_reconciliation),
        dir.0.parent().unwrap(),
    );
    command
        .env(STAGE_IDENTITY, identity.encode())
        .env(arc_core::ARC_DB_PATH, dir.1.join("arc.sqlite3"))
        .stdin(Stdio::null());
    let mut interrupted = child_watchdog::Owned::spawn(&mut command).unwrap();
    assert_eq!(
        interrupted.wait("interrupted detach").unwrap().code(),
        Some(INTERRUPTED)
    );
    assert!(!member.exists());
    command.env(VERIFY_RESTART, "1");
    let mut restarted = child_watchdog::Owned::spawn(&mut command).unwrap();
    assert!(restarted.wait("restarted recovery").unwrap().success());
    let stage = dir
        .1
        .join("sweep-staging")
        .join(staged_path(&dir, &identity).file_name().unwrap());
    assert_eq!(
        fs::read(stage.join("payload/artifact.o")).unwrap(),
        b"recoverable"
    );
    assert!(stage.join("restore.json").is_file());
}
