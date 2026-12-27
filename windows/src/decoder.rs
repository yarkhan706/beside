//! H.264 decoding with the decoder built into Windows (Media Foundation).

use crate::color::{to_image, Matrix, Nv12};
use crate::protocol::Size;
use anyhow::{Context, Result};
use eframe::egui::ColorImage;
use std::mem::ManuallyDrop;
use windows::core::GUID;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

const H264_DECODER: GUID = GUID::from_u128(0x62ce7e72_4c71_4d20_b15d_452831a87d9d);
const PROGRESSIVE: u32 = 2;
const YUV_MATRIX_BT601: u32 = 2;

pub struct Decoder {
    transform: IMFTransform,
    video: Size,
    output: OutputFormat,
}

struct OutputFormat {
    stride: usize,
    plane_height: usize,
    matrix: Matrix,
}

impl Decoder {
    /// Must be created and used on the same thread.
    pub fn new(video: Size) -> Result<Self> {
        unsafe {
            let _already_initialised = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let transform: IMFTransform = CoCreateInstance(&H264_DECODER, None, CLSCTX_INPROC_SERVER)
                .context("Windows' H.264 video decoder is missing")?;
            transform.GetAttributes()?.SetUINT32(&MF_LOW_LATENCY, 1)?;
            transform.SetInputType(0, &h264_type(video)?, 0)?;
            let output = choose_output(&transform)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self { transform, video, output })
        }
    }

    /// Decodes one packet and returns the newest finished picture, if any.
    pub fn decode(&mut self, packet: &[u8]) -> Result<Option<ColorImage>> {
        unsafe { self.transform.ProcessInput(0, &sample_from(packet)?, 0)? };
        let mut newest = None;
        while let Some(sample) = self.next_output()? {
            newest = self.to_picture(&sample)?;
        }
        Ok(newest)
    }

    fn next_output(&mut self) -> Result<Option<IMFSample>> {
        loop {
            let (result, sample) = unsafe { self.process_output()? };
            match result {
                Ok(()) => return Ok(sample),
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.output = unsafe { choose_output(&self.transform)? };
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    unsafe fn process_output(&self) -> Result<(windows::core::Result<()>, Option<IMFSample>)> {
        let info = self.transform.GetOutputStreamInfo(0)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize)?)?;
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(Some(sample)), ..Default::default() }];
        let mut status = 0;
        let result = self.transform.ProcessOutput(0, &mut buffers, &mut status);
        let [buffer] = buffers;
        drop(ManuallyDrop::into_inner(buffer.pEvents));
        Ok((result, ManuallyDrop::into_inner(buffer.pSample)))
    }

    fn to_picture(&self, sample: &IMFSample) -> Result<Option<ColorImage>> {
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut start = std::ptr::null_mut();
            let mut length = 0;
            buffer.Lock(&mut start, None, Some(&mut length))?;
            let picture = to_image(&Nv12 {
                data: std::slice::from_raw_parts(start, length as usize),
                stride: self.output.stride,
                plane_height: self.output.plane_height,
                width: self.video.width as usize,
                height: self.video.height as usize,
                matrix: self.output.matrix,
            });
            buffer.Unlock()?;
            Ok(picture)
        }
    }
}

unsafe fn h264_type(video: Size) -> Result<IMFMediaType> {
    let media_type = MFCreateMediaType()?;
    media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    media_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
    media_type.SetUINT32(&MF_MT_INTERLACE_MODE, PROGRESSIVE)?;
    media_type.SetUINT64(&MF_MT_FRAME_SIZE, (video.width as u64) << 32 | video.height as u64)?;
    Ok(media_type)
}

unsafe fn choose_output(transform: &IMFTransform) -> Result<OutputFormat> {
    for index in 0.. {
        let candidate = transform.GetOutputAvailableType(0, index).context("the decoder offers no NV12 output")?;
        if candidate.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 {
            continue;
        }
        transform.SetOutputType(0, &candidate, 0)?;
        let frame_size = candidate.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let coded_width = (frame_size >> 32) as usize;
        let stride = candidate.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(coded_width, |stride| stride as usize);
        let is_bt601 = candidate.GetUINT32(&MF_MT_YUV_MATRIX).is_ok_and(|matrix| matrix == YUV_MATRIX_BT601);
        return Ok(OutputFormat {
            stride,
            plane_height: frame_size as u32 as usize,
            matrix: if is_bt601 { Matrix::Bt601 } else { Matrix::Bt709 },
        });
    }
    unreachable!("the loop ends by returning or failing")
}

unsafe fn sample_from(packet: &[u8]) -> Result<IMFSample> {
    let buffer = MFCreateMemoryBuffer(packet.len() as u32)?;
    let mut start = std::ptr::null_mut();
    buffer.Lock(&mut start, None, None)?;
    std::ptr::copy_nonoverlapping(packet.as_ptr(), start, packet.len());
    buffer.Unlock()?;
    buffer.SetCurrentLength(packet.len() as u32)?;
    let sample = MFCreateSample()?;
    sample.AddBuffer(&buffer)?;
    Ok(sample)
}
