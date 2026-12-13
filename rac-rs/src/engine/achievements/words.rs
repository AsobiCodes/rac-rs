//! [JP19 X2] The words the HUD-pass achievements texts (hint badge, F6 list, pop-up) speak in the five PAL languages. The pack's own
//! pages (R&C1 `pause_ach.rs`, R&C2 `modern_ach.rs`) have their own T5 words; this pass is drawn by the engine's 5x7 overlay font
//! (capitals, ASCII only), so every word here is plain ASCII with the accents left off. The language is the pack's UI language
//! (`Pack::ui.lang`, the Options -> Language row); on a Japanese disc it is 0 (English keys) and `ui::ja` translates the line after.
//! The achievement names and descriptions themselves are the game packs' English `DEFS` (not translated).
use super::CheatCause;
use crate::ui::rows::{pick, T5};

/// The language index (0 = en, 1 = fr, 2 = de, 3 = es, 4 = it) the HUD-pass texts speak now.
pub(super) fn lang() -> usize {
	#[cfg(test)]
	if let Some(l) = TEST_LANG.with(|c| c.get()) {
		return l;
	}
	if crate::ui::ja::on() {
		return 0;
	}
	crate::pack::get().ui.map_or(0, |u| (u.lang)().min(4))
}

#[cfg(test)]
thread_local! {
	static TEST_LANG: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Tests: the language `lang()` answers on this thread (None = the pack's own), so the PAL-language paths of the HUD pass can be drawn.
#[cfg(test)]
pub(super) fn set_test_lang(l: Option<usize>) {
	TEST_LANG.with(|c| c.set(l));
}

pub(super) const ACHIEVEMENTS: T5 = ["ACHIEVEMENTS", "SUCCES", "ERFOLGE", "LOGROS", "OBIETTIVI"];
const OFF_DEBUG: T5 = ["OFF: DEBUG MODE", "DESACTIVE: MODE DEBUG", "AUS: DEBUG-MODUS", "DESACTIVADO: MODO DEBUG", "DISATTIVATO: MODALITA DEBUG"];
const OFF_OLD_SAVE: T5 = [
	"OFF: OLD QUICK SAVE",
	"DESACTIVE: ANCIENNE SAUVEGARDE RAPIDE",
	"AUS: ALTER SCHNELLSPEICHERSTAND",
	"DESACTIVADO: GUARDADO RAPIDO ANTIGUO",
	"DISATTIVATO: VECCHIO SALVATAGGIO RAPIDO",
];
const OFF_STATE: T5 = [
	"OFF: STATE START",
	"DESACTIVE: DEPART D'UN ETAT SAUVE",
	"AUS: START AUS ZUSTANDSDATEI",
	"DESACTIVADO: INICIO DESDE ESTADO",
	"DISATTIVATO: AVVIO DA STATO SALVATO",
];
const LINE_DEBUG: T5 = [
	"ACHIEVEMENTS ARE OFF FOR THIS SESSION: DEBUG MODE WAS ON",
	"SUCCES DESACTIVES POUR CETTE SESSION: LE MODE DEBUG ETAIT ACTIVE",
	"ERFOLGE SIND IN DIESER SITZUNG AUS: DER DEBUG-MODUS WAR AN",
	"LOGROS DESACTIVADOS EN ESTA SESION: EL MODO DEBUG ESTABA ACTIVADO",
	"OBIETTIVI DISATTIVATI IN QUESTA SESSIONE: LA MODALITA DEBUG ERA ATTIVA",
];
const LINE_OLD_SAVE: T5 = [
	"ACHIEVEMENTS ARE OFF FOR THIS SESSION: THIS QUICK SAVE HAS NO OWN-PLAY MARK",
	"SUCCES DESACTIVES POUR CETTE SESSION: CETTE SAUVEGARDE RAPIDE N'A PAS DE MARQUE DE JEU PERSONNEL",
	"ERFOLGE SIND IN DIESER SITZUNG AUS: DIESER SCHNELLSPEICHERSTAND HAT KEINE MARKE FUER EIGENES SPIEL",
	"LOGROS DESACTIVADOS EN ESTA SESION: ESTE GUARDADO RAPIDO NO TIENE MARCA DE PARTIDA PROPIA",
	"OBIETTIVI DISATTIVATI IN QUESTA SESSIONE: QUESTO SALVATAGGIO RAPIDO NON HA IL SEGNO DI GIOCO PROPRIO",
];
const LINE_STATE: T5 = [
	"ACHIEVEMENTS ARE OFF FOR THIS SESSION: IT STARTED FROM A SAVED STATE",
	"SUCCES DESACTIVES POUR CETTE SESSION: ELLE A DEMARRE D'UN ETAT SAUVEGARDE",
	"ERFOLGE SIND IN DIESER SITZUNG AUS: SIE STARTETE AUS EINEM GESPEICHERTEN ZUSTAND",
	"LOGROS DESACTIVADOS EN ESTA SESION: SE INICIO DESDE UN ESTADO GUARDADO",
	"OBIETTIVI DISATTIVATI IN QUESTA SESSIONE: E PARTITA DA UNO STATO SALVATO",
];
const FOOTER: T5 = [
	"UP/DOWN SCROLL   L1/R1 PAGE   F6/ESC/CIRCLE/TRIANGLE CLOSE",
	"HAUT/BAS DEFILER   L1/R1 PAGE   F6/ECHAP/ROND/TRIANGLE FERMER",
	"HOCH/RUNTER BLAETTERN   L1/R1 SEITE   F6/ESC/KREIS/DREIECK SCHLIESSEN",
	"ARRIBA/ABAJO DESPLAZAR   L1/R1 PAGINA   F6/ESC/CIRCULO/TRIANGULO CERRAR",
	"SU/GIU SCORRI   L1/R1 PAGINA   F6/ESC/CERCHIO/TRIANGOLO CHIUDI",
];
const UNLOCKED: T5 = ["UNLOCKED", "DEBLOQUE", "FREIGESCHALTET", "DESBLOQUEADO", "SBLOCCATO"];
const LOCKED: T5 = ["LOCKED", "VERROUILLE", "GESPERRT", "BLOQUEADO", "BLOCCATO"];
const HIDDEN_NAME: T5 = ["HIDDEN TROPHY", "SUCCES CACHE", "VERBORGENER ERFOLG", "LOGRO OCULTO", "OBIETTIVO NASCOSTO"];
const HIDDEN_DESC: T5 = [
	"KEEP PLAYING TO FIND OUT",
	"CONTINUEZ A JOUER POUR LE DECOUVRIR",
	"SPIEL WEITER, UM ES HERAUSZUFINDEN",
	"SIGUE JUGANDO PARA DESCUBRIRLO",
	"CONTINUA A GIOCARE PER SCOPRIRLO",
];
const TOAST: T5 = ["ACHIEVEMENT UNLOCKED", "SUCCES DEBLOQUE", "ERFOLG FREIGESCHALTET", "LOGRO DESBLOQUEADO", "OBIETTIVO SBLOCCATO"];
const GRADES: [T5; 4] = [
	["BRONZE", "BRONZE", "BRONZE", "BRONCE", "BRONZO"],
	["SILVER", "ARGENT", "SILBER", "PLATA", "ARGENTO"],
	["GOLD", "OR", "GOLD", "ORO", "ORO"],
	["PLATINUM", "PLATINE", "PLATIN", "PLATINO", "PLATINO"],
];

pub(super) fn off_tail(cause: CheatCause, lang: usize) -> Option<&'static str> {
	match cause {
		CheatCause::None => None,
		CheatCause::Debug => Some(pick(&OFF_DEBUG, lang)),
		CheatCause::OldSave => Some(pick(&OFF_OLD_SAVE, lang)),
		CheatCause::Other => Some(pick(&OFF_STATE, lang)),
	}
}

/// The list's cheat line (Debug is the default arm, as `screen::cheat_line`).
pub(super) fn cheat_line(cause: CheatCause, lang: usize) -> &'static str {
	match cause {
		CheatCause::OldSave => pick(&LINE_OLD_SAVE, lang),
		CheatCause::Other => pick(&LINE_STATE, lang),
		_ => pick(&LINE_DEBUG, lang),
	}
}

pub(super) fn footer(lang: usize) -> &'static str {
	pick(&FOOTER, lang)
}

pub(super) fn status_word(unlocked: bool, lang: usize) -> &'static str {
	pick(if unlocked { &UNLOCKED } else { &LOCKED }, lang)
}

pub(super) fn hidden(lang: usize) -> (&'static str, &'static str) {
	(pick(&HIDDEN_NAME, lang), pick(&HIDDEN_DESC, lang))
}

pub(super) fn toast_head(lang: usize) -> &'static str {
	pick(&TOAST, lang)
}

pub(super) fn grade(g: super::Grade, lang: usize) -> &'static str {
	pick(&GRADES[g as usize], lang)
}

/// The list header: the word, then the counts and the percentage.
pub(super) fn header(got: usize, all: usize, pct: usize, lang: usize) -> String {
	format!("{}   {got} / {all}   {pct}%", pick(&ACHIEVEMENTS, lang))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_word_has_five_ascii_texts_and_the_english_one_is_the_old_literal() {
		let words: Vec<&T5> = vec![&ACHIEVEMENTS, &OFF_DEBUG, &OFF_OLD_SAVE, &OFF_STATE, &LINE_DEBUG, &LINE_OLD_SAVE, &LINE_STATE, &FOOTER, &UNLOCKED, &LOCKED, &HIDDEN_NAME, &HIDDEN_DESC, &TOAST];
		for t in words.iter().copied().chain(GRADES.iter()) {
			for (i, s) in t.iter().enumerate() {
				assert!(s.is_ascii() && !s.is_empty(), "lang {i}: {s}");
				assert_eq!(*s, s.to_ascii_uppercase(), "the overlay font draws capitals: {s}");
			}
		}
		for t in words {
			assert!(t[1..].iter().all(|s| *s != t[0]), "a PAL language still English: {t:?}");
		}
		assert_eq!(footer(0), "UP/DOWN SCROLL   L1/R1 PAGE   F6/ESC/CIRCLE/TRIANGLE CLOSE");
		assert_eq!(header(3, 35, 8, 0), "ACHIEVEMENTS   3 / 35   8%");
		assert_eq!(header(3, 35, 8, 2), "ERFOLGE   3 / 35   8%");
	}
}
