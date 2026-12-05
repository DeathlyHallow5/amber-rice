pub mod audio;
pub mod disks;
pub mod network;
pub mod overview;
pub mod packages;
pub mod rice;
pub mod security;
pub mod tasks;
pub mod terminal;
pub mod wifi;

/// Данные NVIDIA GPU через nvidia-smi.
#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub name: String,
    pub util: f64,
    pub temp: f64,
    pub mem_used: u64,
    pub mem_total: u64,
    pub power: f64,
}

fn parse_gpu(line: &str) -> Option<Gpu> {
    let f: Vec<&str> = line.split(',').map(str::trim).collect();
    let n = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    (f.len() >= 6).then(|| Gpu {
        name: f[0].to_string(),
        util: n(1),
        temp: n(2),
        mem_used: (n(3) * 1024.0 * 1024.0) as u64,
        mem_total: (n(4) * 1024.0 * 1024.0) as u64,
        power: n(5),
    })
}

static GPU: std::sync::OnceLock<std::sync::Arc<std::sync::Mutex<Option<Gpu>>>> = std::sync::OnceLock::new();

/// Последние данные GPU. Один `nvidia-smi -lms 1000` работает в фоне всё время жизни панели
/// (запуск nvidia-smi каждую секунду стоил бы ~5% ядра). Умирает вместе с панелью (PDEATHSIG).
pub fn read_gpu() -> Option<Gpu> {
    let slot = GPU.get_or_init(|| {
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let s2 = slot.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            use std::os::unix::process::CommandExt;
            let mut cmd = std::process::Command::new("nvidia-smi");
            cmd.args([
                "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total,power.draw",
                "--format=csv,noheader,nounits",
                "-lms",
                "1000",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
            unsafe {
                cmd.pre_exec(|| {
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                    Ok(())
                });
            }
            let Ok(mut child) = cmd.spawn() else { return };
            let out = child.stdout.take().unwrap();
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(g) = parse_gpu(&line) {
                    *s2.lock().unwrap() = Some(g);
                }
            }
        });
        // первое значение — синхронно, чтобы не показывать пустоту
        if let Some(g) = crate::util::run(
            "nvidia-smi",
            &["--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total,power.draw", "--format=csv,noheader,nounits"],
        )
        .and_then(|o| o.lines().next().and_then(parse_gpu))
        {
            *slot.lock().unwrap() = Some(g);
        }
        slot
    });
    slot.lock().unwrap().clone().or_else(amd_gpu)
}

/// AMD (amdgpu): те же данные из sysfs — дёшево, можно читать на каждом тике.
/// Берём карту с заметной собственной памятью (дискретную), встроенную пропускаем.
fn amd_gpu() -> Option<Gpu> {
    let rd = std::fs::read_dir("/sys/class/drm").ok()?;
    let num = |p: &std::path::Path| std::fs::read_to_string(p).ok().and_then(|s| s.trim().parse::<f64>().ok());
    let mut cards: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("card") && !n.to_string_lossy().contains('-'))).collect();
    cards.sort();
    for c in cards {
        let d = c.join("device");
        let Some(util) = num(&d.join("gpu_busy_percent")) else { continue };
        let total = num(&d.join("mem_info_vram_total")).unwrap_or(0.0);
        if total < 256.0 * 1024.0 * 1024.0 {
            continue;
        }
        let hw = std::fs::read_dir(d.join("hwmon")).ok().and_then(|mut r| r.next()).and_then(|e| e.ok()).map(|e| e.path());
        let temp = hw.as_ref().and_then(|h| num(&h.join("temp1_input"))).unwrap_or(0.0) / 1000.0;
        let power = hw.as_ref().and_then(|h| num(&h.join("power1_average")).or_else(|| num(&h.join("power1_input")))).unwrap_or(0.0) / 1e6;
        let name = std::fs::read_to_string(d.join("product_name")).map(|s| s.trim().to_string()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "AMD Radeon".into());
        return Some(Gpu { name, util, temp, mem_used: num(&d.join("mem_info_vram_used")).unwrap_or(0.0) as u64, mem_total: total as u64, power });
    }
    None
}
