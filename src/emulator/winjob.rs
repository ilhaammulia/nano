//! Follows an emulator that replaces its own process while it runs (Windows only).
//!
//! Tinydroid starts a new copy of itself for each app it opens, and the old copy ends.
//! Watching only the first process would make Nano think the game was closed. A Windows job
//! object holds the first process and everything it starts, so Nano can see them all.

use std::collections::HashSet;
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::time::{Duration, Instant};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicProcessIdList, QueryInformationJobObject,
    TerminateJobObject,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Most processes Nano reads from one job. An emulator has a handful.
const MAX_PIDS: usize = 256;

/// Same layout as `JOBOBJECT_BASIC_PROCESS_ID_LIST`, with room for more than one id.
#[repr(C)]
struct PidList {
    assigned: u32,
    count: u32,
    ids: [usize; MAX_PIDS],
}

pub struct Job {
    handle: HANDLE,
    /// Program file name in lower case. Other programs in the job (a browser that an app
    /// opened, for example) do not count as the emulator.
    exe_name: String,
}

// A job handle may be used from any thread.
unsafe impl Send for Job {}

impl Job {
    /// Put `child` into a new job. `None` when Windows refuses; Nano then watches the child only.
    pub fn follow(child: &Child, exe_name: &str) -> Option<Self> {
        unsafe {
            let handle = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let job = Self { handle, exe_name: exe_name.to_lowercase() };
            AssignProcessToJobObject(handle, HANDLE(child.as_raw_handle())).ok()?;
            Some(job)
        }
    }

    /// Ids of the emulator's processes that still run.
    fn pids(&self) -> Vec<u32> {
        let mut list = PidList { assigned: 0, count: 0, ids: [0; MAX_PIDS] };
        let read = unsafe {
            QueryInformationJobObject(
                self.handle,
                JobObjectBasicProcessIdList,
                &mut list as *mut PidList as *mut _,
                std::mem::size_of::<PidList>() as u32,
                None,
            )
        };
        if read.is_err() {
            return Vec::new();
        }
        list.ids[..(list.count as usize).min(MAX_PIDS)]
            .iter()
            .map(|&id| id as u32)
            .filter(|&pid| exe_name_of(pid).is_some_and(|name| name == self.exe_name))
            .collect()
    }

    pub fn is_running(&self) -> bool {
        !self.pids().is_empty()
    }

    /// Close the emulator like the X button does, so apps can save. Whatever still runs
    /// after `limit` is ended. Blocks, so call it off the UI thread.
    pub fn stop(&self, limit: Duration) {
        let start = Instant::now();
        // Each process is asked once: a second request makes Tinydroid quit without waiting
        // for the app. A copy that takes over while we wait is asked as well.
        let mut asked = HashSet::new();
        loop {
            let pids = self.pids();
            if pids.is_empty() {
                return;
            }
            if start.elapsed() >= limit {
                self.kill();
                return;
            }
            for pid in pids {
                if !asked.contains(&pid) && super::winctl::request_close(pid) {
                    asked.insert(pid);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// End every process in the job at once.
    pub fn kill(&self) {
        let _ = unsafe { TerminateJobObject(self.handle, 1) };
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // Closing the handle does not end the processes in the job.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

fn exe_name_of(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    path.rsplit('\\').next().map(str::to_lowercase)
}
