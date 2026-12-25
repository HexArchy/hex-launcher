//! What this computer is made of: processor, graphics cards that are plugged in now, system version. Read only, never sent anywhere.
//!
//! The readers of the text sources (`/proc`, `/sys`, `system_profiler`) take their root or text as an argument, so they are tested on
//! every OS; the Windows one is in `windows/hardware.rs`.

use crate::platform::Os;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gpu {
    /// As the driver names it ("NVIDIA GeForce RTX 3070 Laptop GPU"). A chip shared by several cards lists them with slashes (Linux).
    pub name: String,
    /// Memory of its own. `None` when it is not known or the chip shares the computer's memory.
    pub vram_bytes: Option<u64>,
}

/// A machine or system for which Valve publishes ratings of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValveOs {
    Deck,
    Machine,
    /// SteamOS on a computer of somebody else.
    SteamOs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardware {
    pub os: Os,
    /// Windows: 10.0.build. macOS: the product version. Linux: zeros (it says nothing about games).
    pub os_version: (u32, u32, u32),
    /// The machine itself is ARM, also when Hex runs in an emulator on it.
    pub arm: bool,
    pub cpu: Option<String>,
    /// Physical memory as sold is not always what the OS reports; this is the OS's number.
    pub ram_bytes: Option<u64>,
    /// Only cards that are there now: an external one counts while it is connected. Software and remote adapters are left out.
    pub gpus: Vec<Gpu>,
    pub valve: Option<ValveOs>,
    /// Secure Boot is on. `None`: this system or this computer does not say.
    pub secure_boot: Option<bool>,
    /// There is a TPM 2.0 that is switched on.
    pub tpm2: Option<bool>,
}

impl Hardware {
    pub fn new(os: Os) -> Hardware {
        Hardware {
            os,
            os_version: (0, 0, 0),
            arm: cfg!(target_arch = "aarch64"),
            cpu: None,
            ram_bytes: None,
            gpus: Vec::new(),
            valve: None,
            secure_boot: None,
            tpm2: None,
        }
    }
}

/// Adapters no game draws with: basic drivers, remote desktops, virtual screens of streaming and VR tools.
pub fn is_virtual_gpu(name: &str) -> bool {
    const NOT_REAL: [&str; 14] = [
        "basic display",
        "basic render",
        "remote display",
        "virtual",
        "mirror",
        "indirect display",
        "idd",
        "parsec",
        "displaylink",
        "hyper-v",
        "vmware",
        "qxl",
        "spacedesk",
        "citrix",
    ];
    let low = name.to_lowercase();
    NOT_REAL.iter().any(|n| low.contains(n))
}

pub(crate) fn one_line(s: &str) -> Option<String> {
    let s = s.trim_end_matches('\0').split_whitespace().collect::<Vec<_>>().join(" ");
    (!s.is_empty()).then_some(s)
}

/// "26.1.2" -> (26, 1, 2)
pub fn version(text: &str) -> (u32, u32, u32) {
    let mut n = text.trim().split('.').map(|p| p.parse().unwrap_or(0));
    let mut next = || n.next().unwrap_or(0);
    (next(), next(), next())
}

// ---- Linux ------------------------------------------------------------------------------------------------------------------------

/// Reads `/proc`, `/sys` and the PCI name list below `root` (`/` outside of tests).
pub fn read_linux(root: &Path) -> Hardware {
    let text = |p: &str| std::fs::read_to_string(root.join(p)).ok();
    let mut hw = Hardware::new(Os::Linux);
    hw.cpu =
        text("proc/cpuinfo").and_then(|t| t.lines().find_map(|l| l.strip_prefix("model name").and_then(|r| r.split_once(':')).and_then(|(_, v)| one_line(v))));
    let dmi = |f: &str| text(&format!("sys/devices/virtual/dmi/id/{f}")).unwrap_or_default().trim().to_string();
    let release = ["etc/os-release", "usr/lib/os-release"].iter().find_map(|p| text(p)).unwrap_or_default();
    let steamos = release.lines().any(|l| l.strip_prefix("ID=").is_some_and(|v| v.trim().trim_matches(['"', '\'']) == "steamos"));
    hw.valve = valve_os(&dmi("sys_vendor"), &dmi("product_name"), steamos);
    let mut cards: Vec<_> =
        std::fs::read_dir(root.join("sys/class/drm")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    cards.retain(|n| n.strip_prefix("card").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit())));
    cards.sort();
    let mut names = None;
    for c in cards {
        let dir = format!("sys/class/drm/{c}/device");
        let hex = |f: &str| text(&format!("{dir}/{f}")).and_then(|t| u16::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok());
        let (Some(vendor), Some(device)) = (hex("vendor"), hex("device")) else { continue };
        let nvidia = || nvidia_model(root, &dir);
        let listed = || {
            let list = names.get_or_insert_with(|| ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"].iter().find_map(|p| text(p)).unwrap_or_default());
            pci_name(list, vendor, device)
        };
        let Some(name) = (if vendor == 0x10de { nvidia() } else { None }).or_else(listed) else {
            // a card without a name is still a card: the judgement has to know there is one it cannot rate
            hw.gpus.push(Gpu { name: format!("PCI {vendor:04x}:{device:04x}"), vram_bytes: None });
            continue;
        };
        if is_virtual_gpu(&name) {
            continue;
        }
        let vram_bytes = text(&format!("{dir}/mem_info_vram_total")).and_then(|t| t.trim().parse().ok()).filter(|b| *b > 0);
        hw.gpus.push(Gpu { name, vram_bytes });
    }
    hw
}

/// Jupiter and Galileo are the Steam Deck (LCD, OLED). Fremont is what the Steam Machine is expected to call itself; under another name it
/// is a computer with SteamOS.
fn valve_os(vendor: &str, product: &str, steamos: bool) -> Option<ValveOs> {
    match (vendor, product) {
        ("Valve", "Jupiter" | "Galileo") => Some(ValveOs::Deck),
        ("Valve", "Fremont") if steamos => Some(ValveOs::Machine),
        _ => steamos.then_some(ValveOs::SteamOs),
    }
}

/// NVIDIA's own driver tells the exact model under the card's PCI address.
fn nvidia_model(root: &Path, dir: &str) -> Option<String> {
    let uevent = std::fs::read_to_string(root.join(dir).join("uevent")).ok()?;
    let slot = uevent.lines().find_map(|l| l.strip_prefix("PCI_SLOT_NAME="))?.trim();
    if slot.contains(['/', '\\']) {
        return None;
    }
    let info = std::fs::read_to_string(root.join("proc/driver/nvidia/gpus").join(slot).join("information")).ok()?;
    info.lines().find_map(|l| l.strip_prefix("Model:")).and_then(one_line)
}

/// "NVIDIA GeForce RTX 3070", "AMD Radeon RX 6800/6800 XT / 6900 XT" from the list every distribution carries: the name in brackets is
/// the one on the box, before it stands the chip.
pub fn pci_name(list: &str, vendor: u16, device: u16) -> Option<String> {
    let brand = match vendor {
        0x10de => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        _ => return None,
    };
    let head = format!("{vendor:04x}  ");
    let want = format!("\t{device:04x}  ");
    let mut lines = list.lines().skip_while(|l| !l.starts_with(&head)).skip(1);
    let line = lines.by_ref().take_while(|l| l.starts_with(['\t', '#']) || l.is_empty()).find_map(|l| l.strip_prefix(&want))?;
    let name = line.rsplit_once('[').and_then(|(_, r)| r.split_once(']')).map_or(line, |(n, _)| n);
    // "Battlemage G31 [Intel Graphics]": no name yet, the chip says more
    let chip = line.split_once(" [").map_or("", |(c, _)| c);
    if name == "Intel Graphics" && !chip.is_empty() {
        return one_line(&format!("Intel {chip} Graphics"));
    }
    // some names carry their maker already
    let name = name.strip_prefix(brand).unwrap_or(name);
    one_line(&format!("{brand} {name}"))
}

// ---- macOS ------------------------------------------------------------------------------------------------------------------------

/// `system_profiler SPDisplaysDataType -json`. Apple's own chips share the memory, so they have none of their own.
pub fn mac_gpus(json: &str) -> Vec<Gpu> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let list = v.get("SPDisplaysDataType").and_then(Value::as_array);
    let card = |g: &Value| {
        let name = ["sppci_model", "_name"].iter().find_map(|k| g.get(*k).and_then(Value::as_str)).and_then(one_line)?;
        let vram = g.get("spdisplays_vram").and_then(Value::as_str).and_then(|s| {
            let (n, unit) = s.split_once(' ')?;
            let n: u64 = n.parse().ok()?;
            Some(if unit.eq_ignore_ascii_case("gb") { n << 30 } else { n << 20 })
        });
        (!is_virtual_gpu(&name)).then_some(Gpu { name, vram_bytes: vram })
    };
    list.into_iter().flatten().filter_map(card).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PCI: &str = "# list\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t163f  VanGogh [AMD Custom GPU 0405]\n\t73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]\n\t\t1002 0e3a  Radeon RX 6900 XT\n10de  NVIDIA Corporation\n\t2484  GA104 [GeForce RTX 3070]\n8086  Intel Corporation\n\t73bf  Not this one\n\t9bc5  CometLake-S GT2 [UHD Graphics 630]\n\te221  Battlemage G31 [Intel Graphics]\n";

    #[test]
    fn names_from_the_pci_list() {
        assert_eq!(pci_name(PCI, 0x1002, 0x73bf).as_deref(), Some("AMD Radeon RX 6800/6800 XT / 6900 XT"));
        assert_eq!(pci_name(PCI, 0x10de, 0x2484).as_deref(), Some("NVIDIA GeForce RTX 3070"));
        assert_eq!(pci_name(PCI, 0x8086, 0x9bc5).as_deref(), Some("Intel UHD Graphics 630"));
        assert_eq!(pci_name(PCI, 0x8086, 0xe221).as_deref(), Some("Intel Battlemage G31 Graphics"));
        assert_eq!(pci_name(PCI, 0x10de, 0x73bf), None, "another maker's number");
        assert_eq!(pci_name("", 0x10de, 0x2484), None);
        assert_eq!(pci_name(PCI, 0x1af4, 0x1050), None, "a virtual machine's card");
    }

    #[test]
    fn a_steam_deck_and_a_pc_with_two_cards() {
        let root = std::env::temp_dir().join(format!("hex-hw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let put = |p: &str, t: &str| {
            let f = root.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        };
        put("proc/cpuinfo", "processor\t: 0\nmodel name\t: AMD Custom APU 0405\n");
        put("sys/devices/virtual/dmi/id/sys_vendor", "Valve\n");
        put("sys/devices/virtual/dmi/id/product_name", "Galileo\n");
        put("usr/share/hwdata/pci.ids", PCI);
        put("sys/class/drm/card0/device/vendor", "0x1002\n");
        put("sys/class/drm/card0/device/device", "0x163f\n");
        put("sys/class/drm/card0/device/mem_info_vram_total", "1073741824\n");
        put("sys/class/drm/card0-eDP-1/status", "connected\n");
        let hw = read_linux(&root);
        assert_eq!(hw.valve, Some(ValveOs::Deck));
        assert_eq!(hw.cpu.as_deref(), Some("AMD Custom APU 0405"));
        assert_eq!(hw.gpus, vec![Gpu { name: "AMD Custom GPU 0405".into(), vram_bytes: Some(1 << 30) }]);

        put("sys/devices/virtual/dmi/id/product_name", "Fremont\n");
        put("sys/class/drm/card1/device/vendor", "0x10de\n");
        put("sys/class/drm/card1/device/device", "0x9999\n");
        put("sys/class/drm/card1/device/uevent", "DRIVER=nvidia\nPCI_SLOT_NAME=0000-01-00.0\n");
        let hw = read_linux(&root);
        assert_eq!(hw.valve, None, "whatever runs on it is not SteamOS");
        put("etc/os-release", "NAME=\"SteamOS\"\nID=steamos\nID_LIKE=arch\n");
        assert_eq!(read_linux(&root).valve, Some(ValveOs::Machine));
        put("sys/devices/virtual/dmi/id/sys_vendor", "LENOVO\n");
        assert_eq!(read_linux(&root).valve, Some(ValveOs::SteamOs));
        put("etc/os-release", "ID=bazzite\nID_LIKE=\"fedora steamos\"\n");
        assert_eq!(read_linux(&root).valve, None);
        assert_eq!(hw.gpus[1].name, "PCI 10de:9999", "an unknown card is not hidden");
        put("proc/driver/nvidia/gpus/0000-01-00.0/information", "Model: \t\t NVIDIA GeForce RTX 5090\nIRQ: 1\n");
        assert_eq!(read_linux(&root).gpus[1].name, "NVIDIA GeForce RTX 5090");
        let _ = std::fs::remove_dir_all(&root);
        assert!(read_linux(&root).gpus.is_empty());
    }

    #[test]
    fn cards_of_a_mac() {
        let j = r#"{"SPDisplaysDataType":[{"_name":"kHW_IntelUHD","sppci_model":"Intel UHD Graphics 630","spdisplays_vram_shared":"1536 MB"},{"_name":"x","sppci_model":"AMD Radeon Pro 5300M","spdisplays_vram":"4 GB"}]}"#;
        let g = mac_gpus(j);
        assert_eq!((g[0].name.as_str(), g[0].vram_bytes), ("Intel UHD Graphics 630", None));
        assert_eq!(g[1].vram_bytes, Some(4 << 30));
        assert_eq!(mac_gpus(r#"{"SPDisplaysDataType":[{"_name":"Apple M1","sppci_model":"Apple M1"}]}"#)[0].name, "Apple M1");
        assert!(mac_gpus("no json").is_empty());
        assert_eq!(version("26.1\n"), (26, 1, 0));
    }

    #[test]
    fn screens_that_are_no_cards() {
        for n in ["Microsoft Basic Display Adapter", "Parsec Virtual Display Adapter", "Meta Virtual Monitor", "SudoMaker Virtual Display Adapter"] {
            assert!(is_virtual_gpu(n), "{n}");
        }
        assert!(!is_virtual_gpu("NVIDIA GeForce RTX 3070") && !is_virtual_gpu("AMD Radeon(TM) Graphics"));
    }

    #[test]
    fn this_computer_answers() {
        let hw = crate::Platform::native().system().hardware().unwrap();
        assert_eq!(hw.os, Os::current());
        assert!(hw.ram_bytes.is_some_and(|b| b > 1 << 28));
        assert!(hw.gpus.iter().all(|g| !g.name.is_empty()));
    }
}
