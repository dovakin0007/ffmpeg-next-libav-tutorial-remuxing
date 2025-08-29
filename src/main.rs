use std::{path::Path, usize};

use ffmpeg_next::{
    self as ffmpeg, Dictionary,
    format::{self, format as format2},
    util::mathematics::{Rescale, Rounding},
    util::media,
};

fn main() {
    ffmpeg::init().unwrap();
    let args = std::env::args().collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!("You need to pass at least two parameters");
        std::process::exit(0)
    }

    let mut input_ctx = format::input(Path::new(&args[1])).expect("unable to open the input ");
    let mut output_ctx =
        format::output(Path::new(&args[2])).expect("unable to allocate output context");

    let mut stream_list = vec![usize::MAX; input_ctx.streams().len()];
    for in_stream in input_ctx.streams() {
        let input_stream = in_stream;
        let mut in_params = input_stream.parameters();
        let in_codec = ffmpeg_next::decoder::find(in_params.id()).unwrap();
        match in_codec.medium() {
            media::Type::Video | media::Type::Audio | media::Type::Subtitle => {
                let mut output_stream = output_ctx
                    .add_stream(in_codec)
                    .expect("failed to add codex to output stream");
                output_stream.set_parameters(in_params.clone());
                
                stream_list.insert(input_stream.index(), input_stream.index());
            }
            _ => {
                stream_list.insert(input_stream.index(), usize::MAX);
                continue;
            }
        }
    }

    format::context::output::dump(&output_ctx, 0, None);

    if !(output_ctx
        .format()
        .flags()
        .contains(format::format::Flags::NO_FILE))
    {
        let _ctx = format::open(&args[2], &format2::Format::Output(output_ctx.format())).unwrap();
    }
    let mut dict = Dictionary::new();
    dict.set("movflags", "frag_keyframe+empty_moov+default_base_moof");
    output_ctx.write_header_with(dict).unwrap();

    for (stream, packet) in input_ctx.packets() {
        if stream.index() == usize::MAX {
            drop(packet);
            continue;
        }
        let mut packet = packet;
        let in_stream = stream;
        packet.set_stream(stream_list[packet.stream()]);
        let out_stream = output_ctx.stream(packet.stream()).unwrap();
        let round_mode = unsafe {
            std::mem::transmute::<u8, Rounding>(
                (Rounding::PassMinMax as u8) | (Rounding::Infinity as u8),
            )
        };
        let in_timebase = &in_stream.time_base();
        let out_timebase = &out_stream.time_base();
        let calulated_pts = packet.pts().unwrap().rescale_with(
            in_timebase.clone(),
            out_timebase.clone(),
            round_mode,
        );
        packet.set_pts(Some(calulated_pts));
        let calculated_dts = packet.dts().unwrap().rescale_with(
            in_timebase.clone(),
            out_timebase.clone(),
            round_mode,
        );
        packet.set_dts(Some(calculated_dts));

        let duration = packet
            .duration()
            .rescale(in_timebase.clone(), out_timebase.clone());
        packet.set_duration(duration);
        packet.set_position(-1);

        packet.write_interleaved(&mut output_ctx).unwrap();
        drop(packet);
    }
    output_ctx.write_trailer().unwrap();
}
