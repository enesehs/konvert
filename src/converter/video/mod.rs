mod extras;
mod hwaccel;
mod runner;
mod target_size;
#[cfg(test)]
mod tests;
mod transcode;

pub use extras::{
    convert_to_gif, convert_to_gif_with_progress, convert_to_gif_with_progress_and_policy,
    convert_to_gif_with_progress_policy_and_strip, extract_audio, extract_audio_with_policy,
    extract_audio_with_policy_and_strip, extract_frames, extract_frames_with_policy, remove_audio,
    remove_audio_with_policy, remove_audio_with_policy_and_strip,
};
pub use hwaccel::{
    HwAccel, detect_hardware_acceleration, probe_av1_nvenc, probe_av1_vaapi,
    probe_av1_vaapi_device, probe_nvenc, probe_vaapi, probe_vaapi_device, probe_vp9_vaapi,
    probe_vp9_vaapi_device, resolve_hwaccel,
};
use runner::{EVEN_DIMENSIONS_VF, apply_strip_metadata_args};
pub use runner::{VideoProgressFn, is_supported_video_target, run_ffmpeg_command};
pub use target_size::{
    calculate_video_bitrates_with_options, compress_video_to_size,
    compress_video_to_size_with_progress, compress_video_to_size_with_progress_and_policy,
    compress_video_to_target_with_progress_and_policy, get_video_duration,
};
pub use transcode::{
    compress_video, compress_video_with_progress, compress_video_with_progress_and_policy,
    compress_video_with_progress_policy_and_strip, convert_video, convert_video_with_progress,
    convert_video_with_progress_and_policy, convert_video_with_progress_policy_and_strip,
    strip_video_metadata, strip_video_metadata_with_policy, web_optimize_video,
    web_optimize_video_with_policy, web_optimize_video_with_policy_and_strip,
};

#[cfg(test)]
use extras::{build_extract_frames_command, build_gif_command, build_remove_audio_command};
#[cfg(test)]
use hwaccel::{map_crf_to_63, map_crf_to_vaapi_255, map_svtav1_preset};
#[cfg(test)]
use target_size::{
    build_ffprobe_duration_command, build_target_size_command, build_target_size_pass1_command,
    build_target_size_pass2_command, calculate_video_bitrates, next_backoff_video_kbps,
};
#[cfg(test)]
use transcode::{
    build_compress_command, build_convert_command, build_convert_command_with_strip,
    build_strip_metadata_command, build_web_optimize_command,
};
