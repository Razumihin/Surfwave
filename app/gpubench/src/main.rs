//! Times one MLS-MPM water step for several particle counts, then checks the water behaves.
use std::time::Instant;
use wgpu::util::DeviceExt;

fn main() {
    let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let ad = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).unwrap();
    let (dev, q) = pollster::block_on(ad.request_device(&wgpu::DeviceDescriptor { required_limits: ad.limits(), ..Default::default() })).unwrap();
    println!("{}", ad.get_info().name);
    let sm = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(include_str!("mpm.wgsl").into()) });
    use wgpu::BufferUsages as B;
    let ent = |b: u32, ty| wgpu::BindGroupLayoutEntry { binding: b, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
    let st = wgpu::BufferBindingType::Storage { read_only: false };
    let bl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[ent(0, st), ent(1, st), ent(2, st), ent(3, wgpu::BufferBindingType::Uniform)] });
    let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bl)], immediate_size: 0 });
    let pipes = ["clear", "p2g", "grid", "g2p"].map(|e| dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: Some(&pl), module: &sm, entry_point: Some(e), compilation_options: Default::default(), cache: None }));
    println!("cell 8 cm, 8 particles per cell");
    for n in [[56u32, 28, 56], [80, 32, 80], [112, 40, 112], [144, 48, 144]] {
        // fill the lower part of one half: a dam about to break
        let mut ps: Vec<[f32; 20]> = vec![];
        for z in 6..(n[2] - 6) * 2 - 6 {
            for y in 6..n[1] {
                for x in 6..(n[0] as f32 * 1.1) as u32 {
                    let mut p = [0f32; 20];
                    p[0] = x as f32 * 0.5 + 0.25;
                    p[1] = y as f32 * 0.5 + 0.25;
                    p[2] = z as f32 * 0.5 + 0.25;
                    p[3] = 8.0;
                    ps.push(p);
                }
            }
        }
        // neighbours in memory should be neighbours in space, as after a periodic sort
        ps.sort_by_key(|p| ((p[2] / 4.0) as u32, (p[1] / 4.0) as u32, (p[0] / 4.0) as u32));
        let count = ps.len() as u32;
        let cells = n[0] * n[1] * n[2];
        // dt 1/720 s, g = 9.81 m/s2 and c = 22 m/s in cells of 0.08 m
        let dt = 1.0f32 / 720.0;
        let (g, c) = (9.81 / 0.08, 22.0f32 / 0.08);
        let mut un = bytemuck::cast_slice::<u32, u8>(&[n[0], n[1], n[2], count]).to_vec();
        un.extend(bytemuck::cast_slice::<f32, u8>(&[dt, g, c * c, 8.0]));
        let pb = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&ps), usage: B::STORAGE | B::COPY_SRC });
        let ga = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: cells as u64 * 16, usage: B::STORAGE, mapped_at_creation: false });
        let gb = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: cells as u64 * 16, usage: B::STORAGE, mapped_at_creation: false });
        let ub = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &un, usage: B::UNIFORM });
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &bl, entries: &[&pb, &ga, &gb, &ub].iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect::<Vec<_>>() });
        let run = |steps: u32| {
            let t = Instant::now();
            let mut e = dev.create_command_encoder(&Default::default());
            {
                let mut p = e.begin_compute_pass(&Default::default());
                p.set_bind_group(0, &bg, &[]);
                for _ in 0..steps {
                    for (i, pipe) in pipes.iter().enumerate() {
                        p.set_pipeline(pipe);
                        p.dispatch_workgroups(if i % 2 == 0 { cells } else { count }.div_ceil(64), 1, 1);
                    }
                }
            }
            q.submit([e.finish()]);
            dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            t.elapsed().as_secs_f64() * 1000.0
        };
        run(24);
        let mut per: Vec<f64> = (0..12).map(|_| run(24) / 24.0).collect();
        per.sort_by(f64::total_cmp);
        // read back: is the water still sane?
        let rb = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: pb.size(), usage: B::COPY_DST | B::MAP_READ, mapped_at_creation: false });
        let mut e = dev.create_command_encoder(&Default::default());
        e.copy_buffer_to_buffer(&pb, 0, &rb, 0, pb.size());
        q.submit([e.finish()]);
        rb.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        dev.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let v = rb.slice(..).get_mapped_range().unwrap();
        let out: &[[f32; 20]] = bytemuck::cast_slice(&v);
        let vmax = out.iter().map(|p| (p[4] * p[4] + p[5] * p[5] + p[6] * p[6]).sqrt() * 0.08).fold(0f32, f32::max);
        let rho = out.iter().map(|p| p[3]).sum::<f32>() / count as f32 / 8.0;
        let m = per[per.len() / 2];
        println!("{count:7} particles = {:5.1} m3, grid {}x{}x{}: {m:5.2} ms/step, {:5.1} ms per 60 fps frame at 12 steps | after {:.2} s: max speed {vmax:.1} m/s, mean density {rho:.2}", count as f64 / 8.0 * 0.08f64.powi(3), n[0], n[1], n[2], m * 12.0, 13.0 * 24.0 * dt);
    }
}
