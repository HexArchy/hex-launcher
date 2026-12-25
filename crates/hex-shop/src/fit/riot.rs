//! What Riot asks of a Windows PC. Its games are not on Steam and its pages have no interface, so the few lines are copied by hand, the
//! names in the words of `req.rs`. Read on 2026-12-25: support.riotgames.com, "Minimum & Recommended PC Specs" (VALORANT) and "Minimum and
//! Recommended System Requirements" (League of Legends, which Teamfight Tactics runs in).

pub struct Wants {
    pub min: &'static [&'static str],
    pub rec: &'static [&'static str],
    /// On Windows 11, for everybody. On Windows 10 VALORANT asks from the rank Ascendant up, not in Korea, and more ranks follow in
    /// 2027: too much for one line, and Hex does not know the rank, so nothing is said there.
    pub secure_boot: bool,
    pub tpm: bool,
}

/// `product`: Riot's own name, "valorant".
pub fn wants(product: &str) -> Option<Wants> {
    match product {
        "valorant" => Some(Wants {
            min: &[
                "OS: Windows 10 (Build 19041+) 64-bit, Windows 11 64-bit",
                "Processor: Intel i3-540, AMD Athlon 200GE",
                "Memory: 4 GB RAM",
                "Graphics: Intel HD 4000, AMD Radeon R5 220",
                "DirectX: 11",
            ],
            rec: &["Processor: Intel i3-4150, AMD Ryzen 3 1200", "Memory: 4 GB RAM", "Graphics: NVIDIA Geforce GT 730, AMD Radeon R7 240"],
            secure_boot: true,
            tpm: true,
        }),
        "league_of_legends" => Some(Wants {
            min: &[
                "OS: Windows 10 (Build 19041+), Windows 11",
                "Processor: Intel Core i3-530, AMD FX-4100",
                "Memory: 2 GB RAM",
                "Graphics: GeForce 400 Series, AMD HD 6570, Intel HD 4600",
                "Video memory: 1 GB",
                "Storage: 16 GB",
            ],
            rec: &[
                "OS: Windows 11",
                "Processor: Intel Core i5-8250, AMD Ryzen 3 1200",
                "Memory: 4 GB RAM",
                "Graphics: NVIDIA GeForce 560, AMD Radeon HD 6950, Intel UHD 630",
                "Video memory: 2 GB",
                "Storage: 16 GB SSD",
            ],
            secure_boot: false,
            tpm: true,
        }),
        _ => None,
    }
}
