//! What headphones there are: what they look like, how long they last and how to ask them for the charge.
//!
//! The table is for the picture and the first forecast. An unknown model works too:
//! its charge comes from Windows, and the program learns the time in a couple of hours.

use super::looks::{self as art, Look};
use windows::core::GUID;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// An earbud without a stem, like Galaxy Buds2 Pro.
    Bean,
    /// With a stem, like AirPods.
    Stem,
    /// Over-ear and on-ear.
    OverEar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Samsung's own channel: every percent and the place of each earbud.
    Samsung { service: GUID, legacy: bool },
    /// AirPods and some Beats broadcast their charge in steps of 10%.
    Apple,
    /// The open Google Fast Pair channel, and if there is none, the charge that Windows sees.
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Model {
    pub look: &'static Look,
    /// Battery life from the specs with noise cancelling. After that the forecast learns from the real drain.
    pub hours: f32,
    pub channel: Channel,
}

const SAMSUNG: GUID = GUID::from_u128(0x2e73a4ad_332d_41fc_90e2_16bef06523f2);
const SERIAL: GUID = GUID::from_u128(0x00001101_0000_1000_8000_00805f9b34fb);
const SAMSUNG_2019: GUID = GUID::from_u128(0x00001102_0000_1000_8000_00805f9b34fd);

const NEW: Channel = Channel::Samsung { service: SAMSUNG, legacy: false };
const OLD: Channel = Channel::Samsung { service: SERIAL, legacy: false };
const FIRST: Channel = Channel::Samsung { service: SAMSUNG_2019, legacy: true };

/// Samsung: exact names before general ones. The channels differ between generations.
const GALAXY: &[(&str, &Look, f32, Channel)] = &[
    ("buds4 pro", &art::BUDS4_PRO, 6.0, NEW),
    ("buds4", &art::BUDS4, 5.0, NEW),
    ("buds3 pro", &art::BUDS3_PRO, 6.0, NEW),
    ("buds3 fe", &art::BUDS3_FE, 6.0, NEW),
    ("buds3", &art::BUDS3, 5.0, NEW),
    ("buds2 pro", &art::BUDS2_PRO, 5.0, NEW),
    ("buds2", &art::BUDS2, 5.0, NEW),
    ("buds core", &art::BUDS_FE, 5.0, NEW),
    ("buds fe", &art::BUDS_FE, 6.0, NEW),
    ("buds pro", &art::BUDS_PRO, 5.0, OLD),
    ("buds live", &art::BUDS_LIVE, 6.0, OLD),
    ("buds+", &art::BUDS, 11.0, OLD),
    ("buds", &art::BUDS, 6.0, FIRST),
];

/// Apple is recognized by the product id: everyone names their AirPods as they like.
const APPLE: &[(u16, &str, &Look, f32)] = &[
    (0x2002, "airpods", &art::AIRPODS, 5.0),
    (0x200F, "airpods", &art::AIRPODS, 5.0),
    (0x2013, "airpods", &art::AIRPODS_3, 6.0),
    (0x2019, "airpods", &art::AIRPODS_4, 5.0),
    (0x201B, "airpods", &art::AIRPODS_4, 4.0),
    (0x2030, "airpods", &art::AIRPODS_4, 5.0),
    (0x2036, "airpods", &art::AIRPODS_4, 5.0),
    (0x200E, "airpods pro", &art::AIRPODS_PRO, 4.5),
    (0x2014, "airpods pro", &art::AIRPODS_PRO, 6.0),
    (0x2024, "airpods pro", &art::AIRPODS_PRO, 6.0),
    (0x2027, "airpods pro", &art::AIRPODS_PRO_3, 8.0),
    (0x200A, "airpods max", &art::AIRPODS_MAX, 20.0),
    (0x201F, "airpods max", &art::AIRPODS_MAX, 20.0),
    (0x202D, "airpods max", &art::AIRPODS_MAX, 20.0),
    (0x2006, "beats solo3", &art::BEATS_SOLO, 40.0),
    (0x2012, "beats fit pro", &art::BEATS_FIT_PRO, 6.0),
];

/// The rest: a part of the name in lower case. The first match wins.
const OTHERS: &[(&str, &Look, f32)] = &[
    // Sony
    ("wf-1000xm3", &art::WF_XM3, 6.0),
    ("wf-1000xm5", &art::WF_XM5, 8.0),
    ("wf-1000xm6", &art::WF_XM6, 8.0),
    ("wf-1000xm", &art::WF_XM4, 8.0),
    ("wf-c700", &art::WF_C, 7.5),
    ("wf-", &art::WF_C, 7.0),
    ("linkbuds s", &art::LINKBUDS_S, 6.0),
    ("linkbuds fit", &art::LINKBUDS_FIT, 5.5),
    ("linkbuds clip", &art::LINKBUDS_CLIP, 9.0),
    ("linkbuds", &art::LINKBUDS, 6.0),
    ("wh-ch520", &art::WH_CH520, 50.0),
    ("wh-ch720", &art::WH_CH720, 35.0),
    ("wh-1000xm5", &art::WH_XM5, 30.0),
    ("wh-1000xm6", &art::WH_XM6, 30.0),
    ("wh-", &art::WH_XM4, 30.0),
    ("ult wear", &art::ULT_WEAR, 30.0),
    // Google, Nothing
    ("pixel buds pro", &art::PIXEL_BUDS_PRO, 7.0),
    ("pixel buds", &art::PIXEL_BUDS, 7.0),
    ("cmf headphone", &art::CMF_HEADPHONE, 50.0),
    ("nothing headphone", &art::NOTHING_HEADPHONE, 35.0),
    ("nothing ear (open)", &art::NOTHING_OPEN, 8.0),
    ("nothing ear (a)", &art::NOTHING_A, 5.0),
    ("nothing ear", &art::NOTHING_EAR, 5.0),
    ("cmf buds pro 2", &art::CMF_BUDS, 6.0),
    ("cmf buds pro", &art::CMF_PRO, 6.0),
    ("cmf buds", &art::CMF_BUDS, 6.0),
    // Beats on the regular channel
    ("beats studio buds", &art::BEATS_STUDIO_BUDS, 5.0),
    ("beats solo buds", &art::BEATS_SOLO_BUDS, 18.0),
    ("powerbeats fit", &art::BEATS_FIT_PRO, 7.0),
    ("powerbeats pro", &art::POWERBEATS, 8.0),
    ("beats solo", &art::BEATS_SOLO, 40.0),
    ("beats studio", &art::BEATS_STUDIO, 24.0),
    // JBL: they put TWS into the name
    ("jbl tune buds", &art::JBL_BUDS, 10.0),
    ("jbl tune beam", &art::JBL_BEAM, 10.0),
    ("jbl tune flex", &art::JBL_FLEX, 6.0),
    ("jbl wave buds", &art::JBL_WAVE_BUDS, 8.0),
    ("jbl vibe buds", &art::JBL_WAVE_BUDS, 8.0),
    ("jbl wave flex", &art::JBL_FLEX, 8.0),
    ("jbl vibe flex", &art::JBL_FLEX, 8.0),
    ("jbl wave", &art::JBL_BEAM, 8.0),
    ("jbl vibe", &art::JBL_BEAM, 8.0),
    ("jbl live flex", &art::JBL_FLEX, 6.0),
    ("jbl live beam 3", &art::JBL_SCREEN, 7.0),
    ("jbl live beam", &art::JBL_FLEX, 7.0),
    ("jbl live buds 3", &art::JBL_LIVE_BUDS, 7.0),
    ("jbl live buds", &art::JBL_BUDS, 7.0),
    ("jbl tour pro 3", &art::JBL_TOUR_PRO, 7.0),
    ("jbl tour pro", &art::JBL_FLEX, 7.0),
    ("jbl tour one", &art::JBL_TOUR_ONE, 35.0),
    ("jbl live", &art::JBL_LIVE, 40.0),
    ("jbl tune", &art::JBL_TUNE, 40.0),
    ("jbl quantum", &art::JBL_QUANTUM, 30.0),
    // Bose
    ("bose qc earbuds", &art::BOSE_EARBUDS, 6.0),
    ("bose qc ultra earbuds", &art::BOSE_EARBUDS, 6.0),
    ("bose quietcomfort earbuds", &art::BOSE_EARBUDS, 6.0),
    ("bose ultra open", &art::BOSE_OPEN, 7.5),
    ("bose qc ultra", &art::BOSE_ULTRA, 24.0),
    ("bose quietcomfort ultra", &art::BOSE_ULTRA, 24.0),
    ("bose qc", &art::BOSE_QC, 24.0),
    ("bose quietcomfort", &art::BOSE_QC, 24.0),
    ("bose nc", &art::BOSE_700, 20.0),
    // Sennheiser, Marshall, Jabra, Technics
    ("momentum true wireless", &art::MOMENTUM_BUDS, 7.0),
    ("mtw", &art::MOMENTUM_BUDS, 7.0),
    ("cx plus", &art::MOMENTUM_BUDS, 6.0),
    ("momentum 4", &art::MOMENTUM, 50.0),
    ("accentum true wireless", &art::MOMENTUM_BUDS, 6.0),
    ("accentum open", &art::STEM, 6.0),
    ("accentum", &art::ACCENTUM, 45.0),
    ("motif", &art::MARSHALL_MOTIF, 6.0),
    ("minor", &art::MARSHALL_MINOR, 7.0),
    ("major", &art::MARSHALL_MAJOR, 80.0),
    ("monitor", &art::MARSHALL_MONITOR, 60.0),
    ("jabra elite 45h", &art::OVER_EAR, 50.0),
    ("jabra elite 85h", &art::OVER_EAR, 36.0),
    ("jabra elite", &art::JABRA_ELITE, 7.0),
    ("jabra evolve", &art::OVER_EAR, 30.0),
    ("eaz-", &art::TECHNICS, 7.0),
    ("eah-az100", &art::TECHNICS, 10.0),
    ("eah-az", &art::TECHNICS, 7.0),
    ("eah-a", &art::OVER_EAR, 45.0),
    // Soundcore
    ("soundcore life q", &art::LIFE_Q, 40.0),
    ("soundcore q", &art::LIFE_Q, 45.0),
    ("soundcore space q", &art::LIFE_Q, 45.0),
    ("soundcore space one", &art::SPACE_ONE, 40.0),
    ("soundcore space a", &art::SOUNDCORE_A, 8.0),
    ("soundcore aerofit", &art::AEROFIT, 11.0),
    ("soundcore liberty", &art::SOUNDCORE, 8.0),
    ("soundcore", &art::SOUNDCORE, 7.0),
    // Skullcandy
    ("dime evo", &art::DIME_EVO, 8.0),
    ("skullcandy dime", &art::DIME, 3.5),
    ("indy evo", &art::STEM, 6.0),
    ("skullcandy indy", &art::STEM, 4.0),
    ("sesh evo", &art::BEAN, 5.0),
    ("crusher evo", &art::CRUSHER, 40.0),
    // Chinese brands with stems
    ("redmi buds", &art::REDMI_BUDS, 6.0),
    ("xiaomi buds 5", &art::XIAOMI_BUDS, 6.0),
    ("xiaomi buds", &art::REDMI_BUDS, 6.0),
    ("mi true wireless", &art::STEM, 5.0),
    ("freebuds studio", &art::OVER_EAR, 20.0),
    ("freebuds pro", &art::FREEBUDS_PRO, 5.0),
    ("freebuds 5i", &art::STEM, 6.0),
    ("freebuds 5", &art::FREEBUDS_5, 3.5),
    ("freeclip 2", &art::FREECLIP_2, 8.0),
    ("freeclip", &art::FREECLIP, 8.0),
    ("freebuds", &art::STEM, 5.0),
    ("honor earbuds", &art::STEM, 6.0),
    ("honor choice", &art::STEM, 6.0),
    ("oneplus buds pro 2", &art::ONEPLUS_PRO_2, 6.0),
    ("oneplus buds pro", &art::ONEPLUS_PRO, 6.0),
    ("oneplus buds", &art::PEBBLE_BUDS, 6.0),
    ("oppo enco", &art::PEBBLE_BUDS, 6.0),
    ("realme buds air7", &art::REALME_AIR, 6.0),
    ("realme buds air 7", &art::REALME_AIR, 6.0),
    ("realme buds", &art::PEBBLE_BUDS, 6.0),
    ("moondrop", &art::STEM, 6.0),
    ("earfun wave", &art::OVER_EAR, 40.0),
    ("earfun", &art::EARFUN, 7.0),
    ("edifier w8", &art::OVER_EAR, 45.0),
    ("edifier", &art::STEM, 6.0),
    ("qcy ht", &art::STEM, 6.0),
    ("qcy h", &art::OVER_EAR, 45.0),
    ("qcy", &art::STEM, 6.0),
    ("haylou s", &art::OVER_EAR, 45.0),
    ("haylou", &art::STEM, 5.0),
    ("baseus bowie h", &art::OVER_EAR, 45.0),
    ("baseus", &art::STEM, 6.0),
    ("tozo ht", &art::OVER_EAR, 45.0),
    ("tozo", &art::BEAN, 7.0),
    // Gaming ones with Bluetooth
    ("arctis gamebuds", &art::GAMEBUDS, 10.0),
    ("arctis", &art::ARCTIS, 30.0),
    ("barracuda", &art::BARRACUDA, 40.0),
    ("hammerhead", &art::STEM, 6.0),
    ("blackshark", &art::BLACKSHARK, 50.0),
    ("cirro buds", &art::BEAN, 4.0),
    ("hyperx", &art::CLOUD, 60.0),
    ("cloud", &art::CLOUD, 60.0),
    ("g435", &art::G435, 18.0),
    ("pro x 2", &art::G_PRO, 50.0),
    // Open ones for sport
    ("openrun", &art::OPENRUN, 10.0),
    ("openfit", &art::OPEN_HOOK, 7.0),
    // Common words, for when the model is unknown
    ("earbuds", &art::BEAN, 6.0),
    ("buds", &art::STEM, 6.0),
    ("tws", &art::STEM, 6.0),
    ("earphones", &art::BEAN, 7.0),
    ("headphones", &art::OVER_EAR, 30.0),
    ("headset", &art::OVER_EAR, 25.0),
];

/// Bluetooth device class: headset, hands-free and headphones. Speakers and cars are not included.
fn worn_on_head(class: u32) -> bool {
    let (major, minor) = (class >> 8 & 0x1F, class >> 2 & 0x3F);
    major == 4 && matches!(minor, 1 | 2 | 6)
}

/// Returns `None` if these are not headphones. `apple` is set when Apple is the vendor.
pub fn recognize(name: &str, class: u32, apple: Option<u16>) -> Option<Model> {
    let name = name.to_lowercase();

    let known = APPLE.iter().find(|a| Some(a.0) == apple);
    // Without the id take the newest model with such a name.
    let known = known.or_else(|| APPLE.iter().filter(|a| name.contains(a.1)).max_by_key(|a| (a.1.len(), a.0)));
    if let Some(&(_, _, look, hours)) = known {
        return Some(Model { look, hours, channel: Channel::Apple });
    }
    // Phones are called "Galaxy" too, and half of the market is just "buds".
    if let Some((_, model)) = name.split_once("galaxy ")
        && let Some(&(_, look, hours, channel)) = GALAXY.iter().find(|g| model.starts_with(g.0))
    {
        return Some(Model { look, hours, channel });
    }
    if let Some(&(_, look, hours)) = OTHERS.iter().find(|o| name.contains(o.0)) {
        // Nothing but the tail tells "JBL TUNE130NC TWS" from on-ear headphones.
        let look = if look.form == Form::OverEar && name.contains("tws") { &art::JBL_BEAM } else { look };
        let hours = if look.form == Form::Stem { hours.min(10.0) } else { hours };
        // A word like "cloud" can be in the name of anything, so the class matters too.
        if class == 0 || worn_on_head(class) {
            return Some(Model { look, hours, channel: Channel::Open });
        }
    }
    worn_on_head(class).then_some(Model { look: &art::OVER_EAR, hours: 20.0, channel: Channel::Open })
}

#[cfg(test)]
mod tests {
    use super::Form::{Bean, OverEar, Stem};
    use super::*;

    const HEADPHONES: u32 = 0x240418;
    const HEADSET: u32 = 0x240404;
    const SPEAKER: u32 = 0x240414;
    const PHONE: u32 = 0x5A020C;

    fn form(name: &str) -> Option<Form> {
        recognize(name, HEADSET, None).map(|m| m.look.form)
    }

    #[test]
    fn galaxy_models_use_their_own_channel() {
        let model = |name| recognize(name, HEADSET, None).unwrap();
        assert_eq!((model("Galaxy Buds2 Pro #3").look.form, model("Galaxy Buds2 Pro #3").channel), (Bean, NEW));
        assert_eq!((model("Galaxy Buds3 Pro (12AB)").look.form, model("Galaxy Buds FE").channel), (Stem, NEW));
        assert_eq!((model("Galaxy Buds Pro (0F1C)").channel, model("Galaxy Buds+ (1234)").channel), (OLD, OLD));
        assert_eq!(model("Galaxy Buds (59FE)").channel, FIRST);
    }

    #[test]
    fn airpods_are_known_by_number_not_by_name() {
        let model = recognize("Tom's headphones", HEADPHONES, Some(0x200A)).unwrap();
        assert_eq!((model.look.form, model.channel), (OverEar, Channel::Apple));
        assert_eq!(recognize("AirPods Pro — Office", HEADPHONES, None).unwrap().hours, 8.0);
        assert_eq!(recognize("AirPods Max", HEADPHONES, None).unwrap().look.form, OverEar);
    }

    #[test]
    fn popular_names() {
        for (name, expected) in [
            ("WH-1000XM5", OverEar),
            ("LE_WH-1000XM4", OverEar),
            ("WF-1000XM5", Bean),
            ("JBL TUNE760NC", OverEar),
            ("JBL TUNE130NC TWS", Stem),
            ("Bose QC Ultra Earbuds", Bean),
            ("Bose QuietComfort 45", OverEar),
            ("soundcore Life Q30", OverEar),
            ("Soundcore Liberty 4 NC", Stem),
            ("Redmi Buds 5 Pro", Stem),
            ("Nothing Ear (2)", Stem),
            ("Pixel Buds Pro", Bean),
            ("MAJOR IV", OverEar),
            ("EAH-AZ80", Bean),
            ("EAH-AZ100", Bean),
            ("EAH-A800", OverEar),
            ("ACCENTUM True Wireless", Bean),
            ("ACCENTUM Open", Stem),
            ("ACCENTUM Wireless", OverEar),
            ("HyperX Cirro Buds Pro", Bean),
            ("HyperX Cloud III Wireless", OverEar),
            ("Skullcandy Dime", Stem),
            ("Skullcandy Indy", Stem),
            ("Sesh Evo", Bean),
            ("Crusher Evo", OverEar),
            ("something unknown", OverEar),
        ] {
            assert_eq!(form(name), Some(expected), "{name}");
        }
    }

    #[test]
    fn ignores_everything_else() {
        assert_eq!(recognize("JBL Flip 6", SPEAKER, None), None);
        assert_eq!(recognize("Galaxy S25", PHONE, None), None);
        assert_eq!(recognize("Xbox Wireless Controller", 0x000508, None), None);
        assert_eq!(recognize("Cloud Speaker", SPEAKER, None), None);
    }
}
