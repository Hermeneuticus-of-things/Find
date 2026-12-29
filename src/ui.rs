//! Text for the interactive terminal only. Never pass this choice to indexing or search.
pub struct Copy {
    pub prompt: &'static str,
    pub none: &'static str,
    pub error: &'static str,
    pub unavailable: &'static str,
    pub long: &'static str,
}
pub fn select(lang: &str) -> Option<Copy> {
    let [prompt, none, error, unavailable, long] = match lang {
        "ro" => [
            "Căutare hibridă · Enter pe o linie goală pentru ieșire",
            "Niciun rezultat.",
            "Căutarea a eșuat.",
            "Catalog indisponibil. Verificați HAVIS_DATA și indexarea.",
            "Căutarea acceptă maximum 512 octeți.",
        ],
        "en" => [
            "Hybrid search · Press Enter on an empty line to exit",
            "No results.",
            "Search failed.",
            "Catalog unavailable. Check HAVIS_DATA and indexing.",
            "Queries are limited to 512 bytes.",
        ],
        "fr" => [
            "Recherche hybride · Appuyez sur Entrée sur une ligne vide pour quitter",
            "Aucun résultat.",
            "Échec de la recherche.",
            "Catalogue indisponible. Vérifiez HAVIS_DATA et l’indexation.",
            "La requête est limitée à 512 octets.",
        ],
        "de" => [
            "Hybridsuche · Zum Beenden in einer leeren Zeile die Eingabetaste drücken",
            "Keine Ergebnisse.",
            "Suche fehlgeschlagen.",
            "Katalog nicht verfügbar. HAVIS_DATA und Indizierung prüfen.",
            "Die Sucheingabe darf höchstens 512 Byte umfassen.",
        ],
        "es" => [
            "Búsqueda híbrida · Pulsa Intro en una línea vacía para salir",
            "Sin resultados.",
            "Error de búsqueda.",
            "Catálogo no disponible. Comprueba HAVIS_DATA y la indexación.",
            "La consulta admite hasta 512 bytes.",
        ],
        _ => return None,
    };
    Some(Copy {
        prompt,
        none,
        error,
        unavailable,
        long,
    })
}

pub struct Session {
    history: std::collections::VecDeque<String>,
    enabled: bool,
    help: &'static str,
}
impl Session {
    pub fn new(lang: &str) -> Self {
        let help = match lang {
            "ro" => "Text simplu sau ? pentru filtre · istoricul este oprit",
            "fr" => "Texte libre ou ? pour filtrer · historique désactivé",
            "de" => "Freitext oder ? für Filter · Verlauf deaktiviert",
            "es" => "Texto libre o ? para filtros · historial desactivado",
            _ => "Plain text or ? for filters · history disabled",
        };
        Self {
            history: Default::default(),
            enabled: false,
            help,
        }
    }
    pub fn header(&self, copy: &Copy) {
        eprintln!(
            "Havis Search · {}\n{}\n?ext:txt,md size:>1kb sort:-size    :help",
            copy.prompt, self.help
        )
    }
    pub fn command(&mut self, line: &str) -> bool {
        match line{
 ":help"=>eprintln!("?name:notes OR (ext:pdf NOT path:old)\n?dupe:true group:hash   ?@work sort:-mtime\n:history on | :history off | :history | :clear"),
 ":history on"=>{self.enabled=true;eprintln!(":history on · 20")},
 ":history off"=>{self.enabled=false;self.history.clear();eprintln!(":history off")},
 ":history"=>{eprintln!(":history · {}",self.history.len());for q in &self.history{eprintln!("{q:?}")}},
 ":clear"=>{self.history.clear();eprintln!(":history · 0")},
 _=>{if self.enabled{if self.history.len()>=20{self.history.pop_front();}self.history.push_back(line.to_owned());}return false}
 }
        true
    }
}
