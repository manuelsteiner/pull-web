//! The drawings of brewers, machines, prep tools, grinders and kettles: which there are, what
//! they're called, and which one fits a name. The art is made by
//! design/pictures/pictures.py (pictures.txt).

use crate::Invalid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Brewer,
    Machine,
    Prep,
    Grinder,
    Kettle,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Brewer => "brewer",
            Kind::Machine => "machine",
            Kind::Prep => "prep",
            Kind::Grinder => "grinder",
            Kind::Kettle => "kettle",
        }
    }

    /// For a name that says nothing.
    fn plain(self) -> &'static str {
        match self {
            Kind::Brewer => "dripper",
            Kind::Machine => "machine",
            Kind::Prep => "tools",
            Kind::Grinder => "grinder",
            Kind::Kettle => "kettle-stove",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    pub key: &'static str,
    pub kind: Kind,
    pub label: &'static str,
    /// Word beginnings that mean this one, comma separated: "wave" fits
    /// "Kalita Wave 155". The longest that fits a name wins.
    pub words: &'static str,
}

const fn pic(kind: Kind, key: &'static str, label: &'static str, words: &'static str) -> Picture {
    Picture { key, kind, label, words }
}

use Kind::{Brewer as B, Grinder as G, Kettle as K, Machine as M, Prep as P};

/// The order settles ties between words of the same length; `offered` is
/// the order they are shown in.
pub const PICTURES: &[Picture] = &[
    pic(B, "origami", "Origami", "origami"),
    pic(B, "v60", "V60", "v60,hario"),
    pic(B, "wave", "Kalita Wave", "kalita,wave"),
    pic(B, "orea-o1", "Orea O1", "orea o1,orea 01,orea,o1"),
    pic(B, "orea-o2", "Orea O2", "orea o2,orea 02,orea v3,orea v4,o2"),
    pic(B, "orea-z1", "Orea Z1", "orea z1,z1,zero bypass,no bypass"),
    pic(B, "stagg-x", "Stagg [X]", "fellow stagg,stagg"),
    pic(B, "april", "April", "april,flat bottom"),
    pic(B, "kono", "Kono", "kono,meimon"),
    pic(B, "december", "December Dripper", "december,gina"),
    pic(B, "tricolate", "Tricolate", "tricolate"),
    pic(B, "chemex", "Chemex", "chemex"),
    pic(B, "woodneck", "Cloth filter", "woodneck,nel,cloth,flannel,sock"),
    pic(B, "dripper", "Dripper", "dripper,pour over,cafec,flower"),
    pic(B, "aeropress", "AeroPress", "aeropress,aero press"),
    pic(B, "switch", "Hario Switch", "switch,hario switch"),
    pic(B, "clever", "Clever Dripper", "clever dripper,clever"),
    pic(B, "frenchpress", "French press", "french press,frenchpress,press pot,cafetiere,bodum,espro"),
    pic(B, "karlsbad", "Karlsbad pot", "karlsbad,bayreuth,walkure"),
    pic(B, "moccamaster", "Filter machine", "moccamaster,technivorm,filter machine,batch brew,aiden,ratio six"),
    pic(B, "xbloom", "xBloom", "xbloom"),
    pic(B, "moka", "Moka pot", "moka,bialetti,mokka,brikka,herdkanne"),
    pic(B, "moka-venus", "Bialetti Venus", "venus,bialetti venus,moka venus"),
    pic(B, "siphon", "Siphon", "siphon,syphon,vacuum pot"),
    pic(B, "cezve", "Cezve", "cezve,ibrik,turkish,briki"),
    pic(B, "coldbrew", "Cold brew bottle", "cold brew,cold drip,mizudashi,toddy"),
    pic(M, "linea-micra", "Linea Micra", "linea micra,micra"),
    pic(M, "linea-mini", "Linea Mini", "linea mini,linea,la marzocco,marzocco,gs3"),
    pic(M, "e61", "E61 machine", "e61,lelit,bianca,mara,ecm,synchronika,rocket,appartamento,profitec,bezzera,quick mill"),
    pic(M, "gaggia-classic", "Gaggia Classic", "gaggia classic,gaggia,rancilio,silvia,ascaso"),
    pic(M, "barista-express", "Machine with grinder", "barista,sage,breville,oracle"),
    pic(M, "bambino", "Compact machine", "bambino,dedica"),
    pic(M, "decent", "Decent", "decent,de1,meticulous"),
    pic(M, "robot", "Cafelat Robot", "robot,cafelat"),
    pic(M, "flair", "Lever press", "flair,lever,rok,pavoni"),
    pic(M, "hand-press", "Hand press", "picopresso,nanopresso,minipresso,wacaco,handpresso"),
    pic(M, "automatic", "Bean-to-cup machine", "automatic,bean to cup,jura,magnifica,lattego,vollautomat"),
    pic(M, "machine", "Espresso machine", "espresso machine"),
    pic(P, "tamper", "Tamper", "tamp"),
    pic(P, "tamper-spring", "Spring-loaded tamper", "spring loaded tamp,spring tamp,spring loaded,calibrated tamp,self levelling tamp,self leveling tamp,normcore tamp"),
    pic(P, "tamper-electric", "Electric tamper", "electric coffee tamp,electric tamp,automatic tamp,auto tamp,et58,cera,puqpress,bosetamp"),
    pic(P, "distributor", "Distributor", "distributor,distribution tool,leveler,leveller,ocd,wedge"),
    pic(P, "wdt", "WDT tool", "wdt,wdt distribution tool,wdt tool,needle distribut,weiss,autocomb,needle"),
    pic(P, "wdt-flick", "Flick WDT", "flick wdt tool,flick"),
    pic(P, "puck-screen", "Puck screen", "puck screen,screen,contact shower"),
    pic(P, "dosing-ring", "Dosing ring", "dosing ring,dosing funnel,funnel,ring"),
    pic(P, "dosing-cup", "Dosing cup", "dosing cup,dose cup,cup"),
    pic(P, "portafilter", "Portafilter", "portafilter,bottomless,naked"),
    pic(P, "basket", "Basket", "basket,vst,ims"),
    pic(P, "shaker", "Shaker", "shaker,blind shaker,shake"),
    pic(P, "spray", "Spray bottle", "rdt,spray,spritz,ross droplet"),
    pic(P, "brush", "Brush", "brush"),
    pic(P, "scale", "Scale", "scale,weigh"),
    pic(P, "paper-cone", "Cone filter", "v60,cone,paper filter,filter paper,paper,papers,origami,abaca,filter"),
    pic(P, "paper-wave", "Wave filter", "kalita wave,kalita,wave,fluted"),
    pic(P, "paper-flat", "Flat-bottom filter", "sibarist fast flat,fast flat,flat,sibarist,orea"),
    pic(P, "paper-round", "Round filter", "for orea z1,orea z1,z1,round,aeropress paper,aeropress filter,aeropress,puck paper,bottom paper,disc,tricolate"),
    pic(P, "metal-filter", "Metal filter", "able disk,able,metal filter,metal disk,mesh,disk"),
    pic(P, "melodrip", "Melodrip", "melodrip,drip assist,dispersion"),
    pic(P, "kettle", "Kettle", "rinse,kettle,water,preheat"),
    pic(P, "server", "Server", "server,carafe,decanter"),
    pic(P, "spoon", "Spoon", "spoon,stir,swirl"),
    pic(P, "tools", "Other", "tool"),
    pic(G, "allground", "AllGround", "allground,all ground,fiorenzato,f64,f83"),
    pic(G, "sculptor", "Timemore Sculptor", "sculptor,064,078,timemore sculptor"),
    pic(G, "ode", "Fellow Ode", "ode,opus,fellow"),
    pic(G, "niche", "Niche Zero", "niche"),
    pic(G, "df64", "Single-dose grinder", "df64,df83,df54,single dos,lagom,option o,acaia orbit,zerno,weber,kafatek"),
    pic(G, "eureka", "Eureka Mignon", "eureka,mignon,specialita"),
    pic(G, "encore", "Baratza Encore", "encore,baratza,virtuoso,sette,smart grinder,wilfa"),
    pic(G, "ek43", "EK43", "ek43,ek 43,mahlkonig,mahlkönig,ditting"),
    pic(G, "aergrind", "Aergrind", "aergrind,feldgrind,feld,made by knock,knock"),
    pic(G, "comandante", "Comandante", "comandante,c40,c60"),
    pic(G, "hand-grinder", "Hand grinder", "hand grinder,handmühle,manual,1zpresso,kingrinder,timemore,chestnut,hario,porlex,rhino,kinu,orphan"),
    pic(G, "grinder", "Grinder", "grinder,mazzer,mahlwerk"),
    pic(K, "stagg-ekg", "Stagg EKG", "stagg,ekg,fellow,corvo"),
    pic(K, "gooseneck-electric", "Electric gooseneck", "gooseneck,brewista,timemore,electric gooseneck,variable,temperature,acaia"),
    pic(K, "buono", "Hario Buono", "buono,hario,kalita"),
    pic(K, "kettle-electric", "Electric kettle", "electric,wasserkocher,smeg,bosch,philips,xiaomi"),
    pic(K, "kettle-stove", "Stovetop kettle", "stove,whistling,induction"),
];

pub fn of(kind: Kind) -> impl Iterator<Item = &'static Picture> {
    PICTURES.iter().filter(move |p| p.kind == kind)
}

/// To choose from: by name, "Other" at the end.
pub fn offered(kind: Kind) -> Vec<&'static Picture> {
    let mut v: Vec<_> = of(kind).collect();
    v.sort_by_key(|p| (p.key == "tools", p.label.to_lowercase()));
    v
}

pub fn find(kind: Kind, key: &str) -> Option<&'static Picture> {
    of(kind).find(|p| p.key == key)
}

/// The inside of the `<svg viewBox="0 0 96 96">`.
pub fn art(key: &str) -> &'static str {
    static ART: std::sync::LazyLock<std::collections::HashMap<&'static str, &'static str>> =
        std::sync::LazyLock::new(|| include_str!("pictures.txt").lines().filter_map(|l| l.split_once('\t')).collect());
    ART.get(key).copied().unwrap_or("")
}

/// Lower case, everything but letters and digits as single spaces.
fn plain_words(s: &str) -> String {
    let mut out = String::from(" ");
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

/// The picture whose longest word fits, the first one on a tie.
/// static/pull.js does the same while a name is typed.
fn matching(kind: Kind, text: &str) -> Option<&'static Picture> {
    let text = plain_words(text);
    let mut best: Option<(&Picture, usize)> = None;
    for p in of(kind) {
        for w in p.words.split(',') {
            if w.len() > best.map_or(0, |b| b.1) && text.contains(&format!(" {w}")) {
                best = Some((p, w.len()));
            }
        }
    }
    best.map(|b| b.0)
}

/// A brew method's picture.
pub fn for_method(method: &str) -> &'static str {
    match method {
        "aeropress" => "aeropress",
        "immersion" => "frenchpress",
        "hybrid" => "clever",
        "moka" => "moka",
        "siphon" => "siphon",
        "turkish" => "cezve",
        "coldbrew" => "coldbrew",
        _ => Kind::Brewer.plain(),
    }
}

/// The picture to show: the chosen one; else what the texts say, the first
/// that says something (name, then model or note); else the plain one.
pub fn shown(kind: Kind, chosen: Option<&str>, texts: &[&str], method: Option<&str>) -> &'static str {
    chosen
        .and_then(|k| find(kind, k))
        .or_else(|| texts.iter().find_map(|t| matching(kind, t)))
        .map(|p| p.key)
        .unwrap_or_else(|| method.map_or(kind.plain(), for_method))
}

/// A choice as sent: empty is automatic.
pub fn check(kind: Kind, key: &str) -> Result<Option<&'static str>, Invalid> {
    match key.trim() {
        "" => Ok(None),
        k => find(kind, k).map(|p| Some(p.key)).ok_or_else(|| Invalid::new(format!("There is no {} picture named {k}", kind.as_str()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_has_art_and_a_key_of_its_own() {
        for (i, p) in PICTURES.iter().enumerate() {
            assert!(!art(p.key).is_empty(), "{} has no art", p.key);
            assert!(PICTURES[..i].iter().all(|q| q.key != p.key), "{} twice", p.key);
            assert_eq!(p.words, p.words.to_lowercase());
        }
        assert_eq!(include_str!("pictures.txt").lines().count(), PICTURES.len());
        for m in crate::brew::Method::FILTER {
            assert!(find(Kind::Brewer, for_method(m.as_str())).is_some());
        }
    }

    #[test]
    fn names_find_their_picture() {
        let brewer = |n: &str, m: &str| shown(Kind::Brewer, None, &[n], Some(m));
        for (n, k) in [
            ("Bialetti Venus", "moka-venus"), ("Bialetti Moka Express", "moka"), ("Origami", "origami"), ("Hario V60 02", "v60"), ("Hario Switch", "switch"), ("V60 Switch", "switch"), ("Orea O1", "orea-o1"), ("Orea O2", "orea-o2"),
            ("Orea Z1 MK2", "orea-z1"), ("Fellow Stagg [X]", "stagg-x"), ("Kalita Wave 185", "wave"), ("AeroPress Go", "aeropress"), ("Clever Dripper", "clever"),
        ] {
            assert_eq!(brewer(n, "pourover"), k, "{n}");
        }
        assert_eq!(brewer("Grandma's", "immersion"), "frenchpress");
        assert_eq!(brewer("Something", "pourover"), "dripper");
        let machine = |n: &str, m: &str| shown(Kind::Machine, None, &[n, m], None);
        assert_eq!(machine("Micra", "Linea Micra"), "linea-micra");
        assert_eq!(machine("Kitchen", "Linea Mini"), "linea-mini");
        assert_eq!(machine("Kitchen", ""), "machine");
        for (n, note, k) in [
            ("CERA+ ET58", "electric coffee tamper", "tamper-electric"), ("Normcore WDT Tool", "", "wdt"), ("Normcore WDT Distribution Tool V3", "", "wdt"), ("Subminimal Flick WDT Tool", "", "wdt-flick"),
            ("Normcore Spring-Loaded Tamper V4", "Self-levelling", "tamper-spring"), ("Able Disk Standard", "AeroPress metal filter, 254 µm", "metal-filter"),
            ("Hario V60 01 Paper Filter", "", "paper-cone"), ("Kalita Wave 155 Filter", "", "paper-wave"), ("Sibarist FAST Flat Small (155)", "", "paper-flat"),
            ("Sibarist FAST for Orea Z1", "", "paper-round"), ("Puck screen", "", "puck-screen"), ("Tamp", "", "tamper"), ("RDT", "", "spray"), ("Rinse", "", "kettle"),
            ("Distributor", "", "distributor"), ("Thingy", "a brush, really", "brush"), ("Thingy", "", "tools"),
        ] {
            assert_eq!(shown(Kind::Prep, None, &[n, note], None), k, "{n}");
        }
    }

    #[test]
    fn offered_by_name() {
        let labels = |k| offered(k).iter().map(|p| p.label).collect::<Vec<_>>();
        assert_eq!(labels(Kind::Kettle), ["Electric gooseneck", "Electric kettle", "Hario Buono", "Stagg EKG", "Stovetop kettle"]);
        assert_eq!(labels(Kind::Brewer).last(), Some(&"xBloom"));
        assert_eq!(labels(Kind::Prep).last(), Some(&"Other"));
        let all: usize = [Kind::Brewer, Kind::Machine, Kind::Prep, Kind::Grinder, Kind::Kettle].map(|k| offered(k).len()).iter().sum();
        assert_eq!(all, PICTURES.len());
    }

    #[test]
    fn grinders_and_kettles_find_theirs() {
        for (n, k) in [
            ("Fiorenzato AllGround Sense", "allground"), ("Made By Knock Aergrind", "aergrind"), ("Timemore Sculptor 078SSP", "sculptor"), ("Timemore C3", "hand-grinder"),
            ("Comandante C40", "comandante"), ("Fellow Ode Gen 2", "ode"), ("Mahlkönig EK43", "ek43"), ("Something", "grinder"),
        ] {
            assert_eq!(shown(Kind::Grinder, None, &[n], None), k, "{n}");
        }
        for (n, k) in [("Stagg EKG Pro", "stagg-ekg"), ("Hario Buono", "buono"), ("Electric gooseneck", "gooseneck-electric"), ("Grandma's", "kettle-stove")] {
            assert_eq!(shown(Kind::Kettle, None, &[n], None), k, "{n}");
        }
    }

    #[test]
    fn a_choice_wins_and_an_unknown_one_is_automatic() {
        assert_eq!(shown(Kind::Brewer, Some("chemex"), &["Origami"], None), "chemex");
        assert_eq!(shown(Kind::Brewer, Some("gone"), &["Origami"], None), "origami");
        assert_eq!(check(Kind::Brewer, " "), Ok(None));
        assert_eq!(check(Kind::Brewer, "chemex"), Ok(Some("chemex")));
        assert!(check(Kind::Brewer, "wdt").is_err());
    }
}
