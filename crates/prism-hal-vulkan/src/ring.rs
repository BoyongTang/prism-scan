//! Each slot owns upload, device, output, and CPU readback storage. A slot
//! can be refilled only after its prior copy/dispatch/readback has completed.
use crate::{failure, Mode, PARAM_WORDS, SIEVE_WORDS, TILE_BYTES};
use prism_core::PrismError;
use std::sync::mpsc::{self, Receiver};
use wgpu::{Buffer, BufferDescriptor, BufferUsages as Usage, MapMode};

pub(crate) struct Slot {
    upload: Buffer,
    input: Buffer,
    params: Buffer,
    output: Buffer,
    readback: Buffer,
    bindings: wgpu::BindGroup,
}

type MapResult = Receiver<Result<(), wgpu::BufferAsyncError>>;

pub(crate) struct Ticket {
    submission: wgpu::SubmissionIndex,
    upload_mapped: MapResult,
    readback_mapped: MapResult,
    size: u64,
    pub(crate) incoming: bool,
}

fn request_mapping(buffer: &Buffer, size: u64, mode: MapMode) -> MapResult {
    let (send, receive) = mpsc::channel();
    buffer.slice(..size).map_async(mode, move |status| {
        let _ = send.send(status);
    });
    receive
}

fn mapped(done: &MapResult) -> Result<(), PrismError> {
    done.recv().map_err(failure)?.map_err(failure)
}

impl Slot {
    pub(crate) fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        capacity: usize,
    ) -> Self {
        let buffer = |label, size, usage, mapped_at_creation| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation,
            })
        };
        let output_bytes = (capacity / TILE_BYTES * SIEVE_WORDS * 4) as u64;
        let upload = buffer(
            "mapped upload",
            capacity as u64,
            Usage::MAP_WRITE | Usage::COPY_SRC,
            true,
        );
        let input = buffer(
            "device input",
            capacity as u64,
            Usage::STORAGE | Usage::COPY_DST,
            false,
        );
        let params = buffer(
            "batch and anchor parameters",
            ((PARAM_WORDS + capacity / TILE_BYTES) * 4) as u64,
            Usage::STORAGE | Usage::COPY_DST,
            false,
        );
        let output = buffer(
            "device tile output",
            output_bytes,
            Usage::STORAGE | Usage::COPY_SRC,
            false,
        );
        let readback = buffer(
            "mapped tile readback",
            output_bytes,
            Usage::MAP_READ | Usage::COPY_DST,
            false,
        );
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("WGSL tile buffers"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: input.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: output.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        Self {
            upload,
            input,
            params,
            output,
            readback,
            bindings,
        }
    }

    pub(crate) fn submit(
        &self,
        gpu: &crate::VulkanEngine,
        bytes: &[u8],
        incoming: bool,
        params: &[u8],
        mode: Mode,
    ) -> Ticket {
        let size = bytes.len() as u64;
        self.upload
            .slice(..size)
            .get_mapped_range_mut()
            .copy_from_slice(bytes);
        self.upload.unmap();
        gpu.queue.write_buffer(&self.params, 0, params);
        let tiles = bytes.len() / TILE_BYTES;
        let output_bytes = (tiles * mode.words() * 4) as u64;
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("upload, compute, readback"),
            });
        encoder.copy_buffer_to_buffer(&self.upload, 0, &self.input, 0, size);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("tile scan"),
                timestamp_writes: None,
            });
            pass.set_pipeline(match mode {
                Mode::Scan => &gpu.scan_pipeline,
                Mode::Sieve => &gpu.sieve_pipeline,
            });
            pass.set_bind_group(0, &self.bindings, &[]);
            pass.dispatch_workgroups(tiles as u32, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&self.output, 0, &self.readback, 0, output_bytes);
        let submission = gpu.queue.submit([encoder.finish()]);
        // Both callbacks are queued without blocking. The other slot can be
        // filled while the GPU is executing this command buffer.
        Ticket {
            submission,
            incoming,
            size: output_bytes,
            upload_mapped: request_mapping(&self.upload, self.upload.size(), MapMode::Write),
            readback_mapped: request_mapping(&self.readback, output_bytes, MapMode::Read),
        }
    }

    pub(crate) fn collect(
        &self,
        gpu: &crate::VulkanEngine,
        ticket: Ticket,
        consume: &mut impl FnMut(&[u8], bool) -> Result<(), PrismError>,
    ) -> Result<(), PrismError> {
        gpu.device
            .poll(wgpu::Maintain::WaitForSubmissionIndex(ticket.submission));
        let upload = mapped(&ticket.upload_mapped);
        mapped(&ticket.readback_mapped)?;
        let result = upload.and_then(|()| gpu.check_device()).and_then(|()| {
            let data = self.readback.slice(..ticket.size).get_mapped_range();
            consume(&data, ticket.incoming)
        });
        self.readback.unmap();
        result
    }
}
