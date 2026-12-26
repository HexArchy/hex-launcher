//! Programs whose overlay only their own settings switch off: none of them says where the switch is kept. Epic's is part of the games and
//! has no switch at all.

/// The programs as a person knows them, and the names of their processes on Windows. On a Mac none of them draws over games.
const BY_HAND: [(&str, &[&str]); 7] = [
    ("Discord", &["discord.exe", "discordptb.exe", "discordcanary.exe"]),
    ("NVIDIA App", &["nvidia overlay.exe", "nvidia app.exe"]),
    ("AMD Software", &["radeonsoftware.exe", "amdrsserv.exe"]),
    ("EA app", &["eadesktop.exe"]),
    ("Ubisoft Connect", &["upc.exe", "ubisoftconnect.exe"]),
    ("GOG Galaxy", &["galaxyclient.exe"]),
    ("Battle.net", &["battle.net.exe"]),
];

/// Those of them that run, each once.
pub fn by_hand<'a>(running: impl Iterator<Item = &'a str>) -> Vec<&'static str> {
    let running: std::collections::HashSet<String> = running.map(str::to_ascii_lowercase).collect();
    BY_HAND.into_iter().filter(|(_, exes)| exes.iter().any(|e| running.contains(*e))).map(|(name, _)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_program_once_and_none_of_a_mac() {
        assert_eq!(by_hand(["AMDRSServ.exe", "Discord.exe", "Discord.exe", "RadeonSoftware.exe", "game.exe"].into_iter()), ["Discord", "AMD Software"]);
        assert!(by_hand(["Discord", "steam_osx"].into_iter()).is_empty());
    }
}
