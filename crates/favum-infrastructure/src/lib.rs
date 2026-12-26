pub mod background;
mod document;
mod exe_icon;
mod filesystem;
mod imaging;
pub mod perf;
pub mod persistence;
mod playback;
pub mod runtime;
pub mod window_state;

#[cfg(test)]
mod alloc_counter;
#[cfg(test)]
mod bench;
