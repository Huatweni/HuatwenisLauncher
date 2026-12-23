//! Finishes in-play mesh pipelines on the worker that made them.
//!
//! The NVIDIA driver leaves part of a mesh pipeline's compile to the first
//! `DispatchMesh` recorded with it, on the title's recording thread. Recording
//! one here, into a private list that is closed and never executed, moves that
//! work to the pipeline worker before the pipeline is published.
//!
//! Adapted from Pina Colada v2.PINA.32 (GPL-3.0-or-later), after GimzzyLarp #164.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Instant;

use anyhow::{Context, ensure};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, ID3D12CommandAllocator, ID3D12Device, ID3D12GraphicsCommandList,
    ID3D12GraphicsCommandList6,
};
use windows::core::Interface;

use super::host::HostPipeline;

thread_local! {
    static WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Marks this thread as a pipeline worker. Title threads never warm.
pub(super) fn mark_worker() {
    WORKER.set(true);
}

fn enabled(text: Option<&str>) -> bool {
    !text.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// `LARP_MESH_WARM`, on by default.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| enabled(std::env::var("LARP_MESH_WARM").ok().as_deref()))
}

fn wanted(mesh: bool, worker: bool, startup: bool, on: bool) -> bool {
    mesh && worker && !startup && on
}

/// Warms `p` if it is a mesh pipeline made in play on a worker.
pub(super) fn before_publish(p: &HostPipeline) {
    if wanted(p.mesh, WORKER.get(), super::make::is_startup_held(), on()) {
        warm(p);
    }
}

// The list drops before its allocator.
struct Scratch {
    list: ID3D12GraphicsCommandList,
    allocator: ID3D12CommandAllocator,
    device: ID3D12Device,
}

/// Closed lists, at most one per concurrently warming worker.
static IDLE: LazyLock<Mutex<Vec<Scratch>>> = LazyLock::new(Mutex::default);
static FAILED: AtomicBool = AtomicBool::new(false);
/// Pipelines warmed, and their microseconds.
static WARMED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn idle() -> std::sync::MutexGuard<'static, Vec<Scratch>> {
    IDLE.lock().unwrap_or_else(|e| e.into_inner())
}

fn exercise(kept: Option<Scratch>, p: &HostPipeline) -> anyhow::Result<Scratch> {
    let mut owner: Option<ID3D12Device> = None;
    // SAFETY: the unpublished pipeline is alive throughout recording.
    unsafe { p.pso.GetDevice(&mut owner) }.context("GetDevice")?;
    let device = owner.context("GetDevice returned no device")?;
    let scratch = if let Some(scratch) = kept {
        ensure!(device == scratch.device, "the pipeline and the warm list have different devices");
        // SAFETY: exclusively owned, closed and never submitted.
        unsafe {
            scratch.allocator.Reset().context("allocator Reset")?;
            scratch.list.Reset(&scratch.allocator, None).context("list Reset")?;
        }
        scratch
    } else {
        // SAFETY: plain creations on a live device; the list starts open.
        unsafe {
            let direct = D3D12_COMMAND_LIST_TYPE_DIRECT;
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(direct).context("CreateCommandAllocator")?;
            let list = device.CreateCommandList(0, direct, &allocator, None).context("CreateCommandList")?;
            Scratch { list, allocator, device }
        }
    };
    let l6 = scratch.list.cast::<ID3D12GraphicsCommandList6>().context("ID3D12GraphicsCommandList6")?;
    // SAFETY: an open list of ours, closed below and never executed, with a
    // live root signature and mesh pipeline of the same device.
    unsafe {
        scratch.list.SetGraphicsRootSignature(&p.root);
        super::first_bind::run(p.pso.as_raw() as usize, || scratch.list.SetPipelineState(&p.pso));
        l6.DispatchMesh(1, 1, 1);
        scratch.list.Close().context("list Close")?;
    }
    Ok(scratch)
}

/// Turns itself off after any failure; the pipeline stays valid.
fn warm(p: &HostPipeline) {
    if FAILED.load(Ordering::Relaxed) {
        return;
    }
    let kept = idle().pop();
    let began = Instant::now();
    match exercise(kept, p) {
        Ok(scratch) => idle().push(scratch),
        Err(error) => {
            FAILED.store(true, Ordering::Relaxed);
            idle().clear();
            tracing::warn!(?error, shaders = %p.name, "pipelines: mesh warm-up disabled after a failure");
            return;
        }
    }
    let us = began.elapsed().as_micros() as u64;
    let count = WARMED[0].fetch_add(1, Ordering::Relaxed) + 1;
    let total = WARMED[1].fetch_add(us, Ordering::Relaxed) + us;
    if us >= 5_000 || count.is_power_of_two() {
        tracing::info!(count, this_us = us, total_ms = total / 1000, "pipelines: mesh pipeline finished on its worker (LARP_MESH_WARM)");
    }
}

#[cfg(test)]
mod tests {
    use super::{enabled, wanted};

    #[test]
    fn on_unless_turned_off() {
        assert!(enabled(None) && enabled(Some("1")) && enabled(Some("")));
        for off in ["0", " OFF ", "false", "No"] {
            assert!(!enabled(Some(off)), "{off}");
        }
    }

    #[test]
    fn only_in_play_mesh_pipelines_on_workers() {
        assert!(wanted(true, true, false, true));
        assert!(!wanted(false, true, false, true), "not a mesh pipeline");
        assert!(!wanted(true, false, false, true), "a title thread");
        assert!(!wanted(true, true, true, true), "startup");
        assert!(!wanted(true, true, false, false), "switched off");
    }
}
