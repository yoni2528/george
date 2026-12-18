use super::*;

/// Opt-in benchmark. Local snapshots only, no model or input events. The old
/// backend creates its usual temporary JPEG, removed before each measurement ends.
#[test]
#[ignore]
fn benchmark_capture() {
    fn dimensions(bytes: &[u8]) -> (usize, usize) {
        assert!(bytes.starts_with(&[255, 216]) && bytes.ends_with(&[255, 217]));
        let mut i = 2;
        while i + 9 < bytes.len() && bytes[i] == 255 {
            let word = |k| u16::from_be_bytes([bytes[i + k], bytes[i + k + 1]]) as usize;
            if matches!(bytes[i + 1], 192..=194) {
                return (word(7), word(5));
            }
            i += 2 + word(2);
        }
        panic!("no JPEG size");
    }
    fn report(label: &str, mut times: Vec<u128>) {
        times.sort();
        println!(
            "{label} n={} p50={:.2}ms p90={:.2}ms",
            times.len(),
            times[times.len() / 2] as f64 / 1000.,
            times[times.len() * 9 / 10] as f64 / 1000.
        );
    }
    let mut old = vec![];
    let mut new = vec![];
    let mut probe = vec![];
    let mut encoding = vec![];
    let mut size = None;
    for i in 0..32 {
        for native in [i % 2 == 0, i % 2 == 1] {
            let start = Instant::now();
            let mut picture = take_picture(native).unwrap();
            let _sample = picture.sample();
            let capture_us = start.elapsed().as_micros();
            assert_eq!(picture.raw.is_some(), native, "unexpected fallback");
            let mut metrics = Measures::default();
            picture.encode(&mut metrics).unwrap();
            let us = start.elapsed().as_micros();
            let actual = dimensions(&picture.data);
            assert_eq!(actual, (picture.size.0 as usize, picture.size.1 as usize));
            assert_eq!(*size.get_or_insert(actual), actual);
            if i == 0 {
                continue;
            }
            if native {
                new.push(us);
                probe.push(capture_us);
                encoding.push(metrics.jpeg_us as u128);
            } else {
                old.push(us);
            }
        }
    }
    println!("JPEG dimensions {:?}", size.unwrap());
    report("legacy", old);
    report("native", new);
    report("native probe", probe);
    report("native encode", encoding);
}

/// Simulate a previously different screen. Capture the real current desktop,
/// but never drive it. Time the whole post-reply delay up to a JPEG ready to send.
#[test]
#[ignore]
fn benchmark_settling() {
    let different = Sample::Exact(Vec::new());
    for navigation in [false, true] {
        let mut runs = [vec![], vec![]];
        for i in 0..11 {
            for legacy in [i % 2 == 0, i % 2 != 0] {
                let mut metrics = Measures { legacy, ..Default::default() };
                let mut observer = Observer { screen: &Screen::Mac, started: now_ms(), metrics: &mut metrics };
                let start = Instant::now();
                if legacy {
                    observer.pause(120);
                }
                let (mut picture, _) = observer.settled(Some(&different), navigation).unwrap();
                picture.encode(&mut metrics).unwrap();
                runs[usize::from(legacy)].push(start.elapsed().as_millis());
                assert_eq!(metrics.native_frames, if legacy { 0 } else { metrics.captures });
            }
        }
        for (legacy, mut v) in runs.into_iter().enumerate() {
            v.sort();
            println!("navigation={navigation}, legacy={legacy}: n={} p50={}ms p90={}ms", v.len(), v[5], v[9]);
        }
    }
}

/// Measure the replay fast path only if a supported destination is already in
/// front. The injected opener can never change focus or launch anything.
#[test]
#[ignore]
fn benchmark_shortcut_present() {
    let app = local::front_app();
    let target = navigation::app_name(&app);
    if !navigation::allowed(target) || !navigation::visible(target) {
        println!("Skipped: no supported app already in front.");
        return;
    }
    let channel = Channel::new(|_| Ok(()));
    let mut times = vec![];
    let route = vec![target.to_owned()];
    for _ in 0..31 {
        let start = Instant::now();
        replay(&Screen::Mac, &route, &channel, "shortcut test", |_| Err("Focus changed".into())).unwrap();
        times.push(start.elapsed().as_micros());
    }
    times.sort();
    println!("already visible: n=31 p50={}us p90={}us", times[15], times[27]);
}
