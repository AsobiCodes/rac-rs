//! The Graphics tab, part 2: Effects (particles, metal, fire, smoke, fur, fur style); all need Enhanced lighting.
use super::costs;
use super::text::*;
use rac_engine::ui::{Cost, Needs, NeedsRule, UiRow, T5};

const FUR_STYLES: &[T5] = &[["Soft", "Doux", "Weich", "Suave", "Morbido"], ["Fluffy", "Duveteux", "Flauschig", "Esponjoso", "Soffice"]];

/// Surface detail's values by level (`rac_engine::detail_option`: 0 Off, 1 Detail, 2 Detail + Bump).
const SURF: &[T5] = &[OFF, ["Detail", "D\u{e9}tail", "Detail", "Detalle", "Dettaglio"], ["Detail + Bump", "D\u{e9}tail + relief", "Detail + Relief", "Detalle + relieve", "Grana + rilievo"]]; // it: "Dettaglio + rilievo" is wider than the value box

/// Weapon effects' values by `wfx_option` row value (0 Original, 1 Enhanced).
const WFX: &[T5] = &[["Original", "Original", "Original", "Original", "Originale"], ["Enhanced", "Am\u{e9}lior\u{e9}", "Verbessert", "Mejorado", "Migliorato"]];

pub static EFFECTS: [UiRow; 11] = [
	row(
		"particles",
		CH,
		["Particles", "Particules", "Partikel", "Part\u{ed}culas", "Particelle"],
		[
			"Classic keeps the original sparks and explosions. Low to High use the improved effects.",
			"Classique garde les \u{e9}tincelles et explosions d'origine. Faible \u{e0} \u{c9}lev\u{e9} utilisent les effets am\u{e9}lior\u{e9}s.",
			"Klassisch beh\u{e4}lt die originalen Funken und Explosionen. Niedrig bis Hoch nutzen die verbesserten Effekte.",
			"Cl\u{e1}sico mantiene las chispas y explosiones originales. De Baja a Alta usan los efectos mejorados.",
			"Classico mantiene le scintille e le esplosioni originali. Da Bassa ad Alta usano gli effetti migliorati.",
		],
		QC,
		3,
		costs::PARTICLES,
		LIGHT,
	),
	// [PC] v0.5.1 test build 17 (user 2026-11-09: "it should be one with metal reflection detail. 3 options and off option"): ONE row,
	// Off = Metal off; Low / Medium / High = Metal on with that floor reflection detail (lane mres: the planar target at 1/8, 1/6, 1/4
	// of the render size per axis, engine viewer/metal_detail.rs). It reads and writes both options-file keys (`metal`, `metal_detail`;
	// rac1 retail/pcmetal.rs `ui_value` / `set_ui`), so old files and the launcher keep their meaning. Not in the Graphics presets.
	row(
		"metal",
		CH,
		["Metal", "M\u{e9}tal", "Metall", "Metal", "Metallo"],
		[
			"Shiny metal: reflections of the sky and the scene, and sharp highlights. Low to High = sharper floor reflections, slower.",
			"M\u{e9}tal brillant : reflets du ciel et de la sc\u{e8}ne, et brillances nettes. De Faible \u{e0} \u{c9}lev\u{e9} = reflets du sol plus nets, plus lent.",
			"Gl\u{e4}nzendes Metall: Spiegelungen von Himmel und Szene und scharfe Glanzlichter. Niedrig bis Hoch = sch\u{e4}rfere Bodenspiegelungen, langsamer.",
			"Metal brillante: reflejos del cielo y de la escena, y brillos n\u{ed}tidos. De Baja a Alta = reflejos del suelo m\u{e1}s n\u{ed}tidos, m\u{e1}s lento.",
			"Metallo lucido: riflessi del cielo e della scena, e luci nitide. Da Bassa ad Alta = riflessi del pavimento pi\u{f9} nitidi, pi\u{f9} lento.",
		],
		Q4,
		0,
		costs::METAL,
		LIGHT,
	),
	row(
		"metal_reflect",
		slider(0, 100, 5, "%"),
		["Metal reflections", "Reflets du m\u{e9}tal", "Metallspiegelung", "Reflejos del metal", "Riflessi del metallo"],
		[
			"How strongly metal mirrors the sky and the scene. 100% = the full shiny look; lower = more matte; 0% = no reflections. Highlights from lights stay.",
			"Intensit\u{e9} des reflets du ciel et de la sc\u{e8}ne sur le m\u{e9}tal. 100 % = tout l'effet brillant ; moins = plus mat ; 0 % = aucun reflet. Les brillances des lumi\u{e8}res restent.",
			"Wie stark Metall Himmel und Szene spiegelt. 100 % = voller Glanz; weniger = matter; 0 % = keine Spiegelung. Glanzlichter von Lampen bleiben.",
			"Cu\u{e1}nto refleja el metal el cielo y la escena. 100 % = todo el brillo; menos = m\u{e1}s mate; 0 % = sin reflejos. Los brillos de las luces se mantienen.",
			"Quanto il metallo riflette cielo e scena. 100% = tutto l'effetto lucido; meno = pi\u{f9} opaco; 0% = nessun riflesso. Le luci nitide restano.",
		],
		NO,
		75,
		Cost::None,
		Some(Needs { row: "metal", min: 1, max: i32::MAX }),
	),
	row(
		"fire",
		CH,
		["Fire", "Feu", "Feuer", "Fuego", "Fuoco"],
		[
			"Realistic flames for weapons, effects and burning buildings. Off is the original fire.",
			"Flammes r\u{e9}alistes pour les armes, les effets et les b\u{e2}timents en feu. Avec Non, c'est le feu d'origine.",
			"Realistische Flammen f\u{fc}r Waffen, Effekte und brennende Geb\u{e4}ude. Aus ist das Originalfeuer.",
			"Llamas realistas para armas, efectos y edificios en llamas. Con No se mantiene el fuego original.",
			"Fiamme realistiche per armi, effetti ed edifici in fiamme. Con No resta il fuoco originale.",
		],
		Q4,
		3,
		costs::FIRE,
		LIGHT,
	),
	row(
		"smoke",
		CH,
		["Smoke", "Fum\u{e9}e", "Rauch", "Humo", "Fumo"],
		[
			"Volumetric smoke from fires and explosions. Off is the original smoke.",
			"Fum\u{e9}e volum\u{e9}trique des feux et des explosions. Avec Non, c'est la fum\u{e9}e d'origine.",
			"Volumetrischer Rauch von Feuern und Explosionen. Aus ist der Originalrauch.",
			"Humo volum\u{e9}trico de fuegos y explosiones. Con No se mantiene el humo original.",
			"Fumo volumetrico da fuochi ed esplosioni. Con No resta il fumo originale.",
		],
		Q4,
		3,
		costs::SMOKE,
		LIGHT,
	),
	row(
		"fur",
		CH,
		["Fur", "Fourrure", "Fell", "Pelo", "Pelo"],
		[
			"Fur shading for Ratchet. Off is the original look.",
			"Ombrage de la fourrure de Ratchet. Avec Non, c'est l'aspect d'origine.",
			"Fell-Schattierung f\u{fc}r Ratchet. Aus ist der Originallook.",
			"Sombreado del pelo de Ratchet. Con No se mantiene el aspecto original.",
			"Ombreggiatura del pelo di Ratchet. Con No resta l'aspetto originale.",
		],
		Q4,
		3,
		costs::FUR,
		LIGHT,
	),
	row(
		"furstyle",
		CH,
		["Fur style", "Style de fourrure", "Fellstil", "Estilo de pelo", "Stile del pelo"],
		[
			"Two looks for the fur: Soft or Fluffy.",
			"Deux aspects pour la fourrure : Doux ou Duveteux.",
			"Zwei Looks f\u{fc}r das Fell: Weich oder Flauschig.",
			"Dos aspectos para el pelo: Suave o Esponjoso.",
			"Due aspetti per il pelo: Morbido o Soffice.",
		],
		FUR_STYLES,
		0,
		Cost::None,
		LIGHT,
	),
	// [PC] Snow & sand (engine/snow_option.rs, viewer/groundfx): no Lighting Enhanced needed; no preset entry (the presets keep their keys).
	row(
		"snow",
		CH,
		["Snow & sand", "Neige et sable", "Schnee und Sand", "Nieve y arena", "Neve e sabbia"],
		[
			"Knee-deep snow and sand that take footprints and kick up powder. Fire melts snow, rockets leave craters in sand. Off is the original ground.",
			"Neige profonde et sable qui gardent les empreintes et soul\u{e8}vent de la poudre. Le feu fait fondre la neige, les roquettes creusent le sable. Avec Non, c'est le sol d'origine.",
			"Kniehoher Schnee und Sand mit Fu\u{df}abdr\u{fc}cken und aufgewirbeltem Pulver. Feuer schmilzt Schnee, Raketen rei\u{df}en Krater in den Sand. Aus ist der Originalboden.",
			"Nieve hasta la rodilla y arena con huellas y polvo levantado. El fuego derrite la nieve y los cohetes abren cr\u{e1}teres en la arena. Con No se mantiene el suelo original.",
			"Neve alta fino al ginocchio e sabbia con impronte e polvere sollevata. Il fuoco scioglie la neve, i razzi scavano crateri nella sabbia. Con No resta il terreno originale.",
		],
		Q4,
		3,
		Cost::Low,
		None,
	),
	// [PC] [b104 BM-1] Surface detail (engine detail_option.rs, viewer/detailfx: a fine grain and bump relief on world surfaces;
	// rac-rs2#10): Off = the original surfaces, Detail = grain only, Detail + Bump (default). Drawn only with Lighting Enhanced
	// (viewer/detailfx.rs `uniform`: zero when the pass is Classic), so the row is greyed under Classic [b105].
	row(
		"surfdetail",
		CH,
		["Surface detail", "D\u{e9}tail des surfaces", "Oberfl\u{e4}chendetail", "Detalle de superficies", "Dettaglio delle superfici"],
		[
			"Fine grain and relief on walls and floors.",
			"Grain fin et relief sur les murs et les sols.",
			"Feine K\u{f6}rnung und Relief auf W\u{e4}nden und B\u{f6}den.",
			"Grano fino y relieve en paredes y suelos.",
			"Grana fine e rilievo su muri e pavimenti.",
		],
		SURF,
		2,
		Cost::Low,
		LIGHT,
	),
	// [PC] [b133 LV2] Lava (engine lava_option.rs, viewer/lavafx): glowing cracks, embers, smoke and light round Gaspar's lava ([b137 L]
	// also the Enhanced Orxon sludge / Aridia mud of the water pass, waterfx/liquid_hq.rs). Original = the
	// game's own lava. Default Enhanced; the presets set it (Low Original, Medium / High Enhanced).
	row(
		"lavalook",
		CH,
		["Lava", "Lave", "Lava", "Lava", "Lava"],
		[
			"Glowing cracks, embers, smoke and light around lava; also toxic sludge and mud. Original is the game's own look.",
			"Fissures lumineuses, braises, fum\u{e9}e et lumi\u{e8}re autour de la lave ; aussi vase toxique et boue. Original est l'aspect du jeu.",
			"Gl\u{fc}hende Risse, Funken, Rauch und Licht um die Lava; auch Giftschlamm und Schlamm. Original ist der Look des Spiels.",
			"Grietas brillantes, brasas, humo y luz alrededor de la lava; tambi\u{e9}n lodo t\u{f3}xico y barro. Original es el aspecto del juego.",
			"Crepe luminose, braci, fumo e luce attorno alla lava; anche melma tossica e fango. Originale \u{e8} l'aspetto del gioco.",
		],
		WFX, // the same two values: 0 Original, 1 Enhanced
		1,
		Cost::Low,
		LIGHT, // [b134 F2] the kit and lavafx draw only with Enhanced lighting: greyed out under Classic
	),
	// [PC] [b126 O] Weapon effects (engine wfx_option.rs, viewer/wfx: new looks for weapon shots; R&C1 rows rac1/wfx_rows.rs since b133).
	// [b133 WD] Default Enhanced (v0.4 test builds; the release default is decided with the user); in the presets (Low Original, Medium / High Enhanced).
	row(
		"weaponfx",
		CH,
		["Weapon effects", "Effets des armes", "Waffeneffekte", "Efectos de armas", "Effetti delle armi"],
		[
			"New looks for weapon shots, flames and impacts. Original is the game's own look.",
			"Nouveaux aspects pour les tirs, les flammes et les impacts. Original est l'aspect du jeu.",
			"Neue Optik f\u{fc}r Waffensch\u{fc}sse, Flammen und Einschl\u{e4}ge. Original ist der Look des Spiels.",
			"Nuevos aspectos para disparos, llamas e impactos. Original es el aspecto del juego.",
			"Nuovi aspetti per colpi, fiamme e impatti. Originale \u{e8} l'aspetto del gioco.",
		],
		WFX,
		rac_engine::wfx_option::DEFAULT as i32,
		Cost::Low,
		LIGHT, // [b134 F2] as Lava: the kit draws only with Enhanced lighting
	),
];

/// Metal reflections are hidden while Metal is Off (user 2026-11-08: hidden, not dimmed). No banner. Its fix sets High (the reflection
/// detail default, rac1 retail/pcmetal.rs `DETAIL_DEFAULT`).
pub const NEEDS_METAL: NeedsRule = NeedsRule {
	row: "metal",
	set_to: 3,
	for_row: "",
	fix: Some(crate::retail::pcmetal::saved_ui_value), // tb17 review: restore the saved Low / Medium / High, not always High
	banner: t(""),
	detail: [
		"Applies while Metal is not Off. Metal is {} now.",
		"S'applique tant que le m\u{e9}tal n'est pas sur Non. Il est sur {} pour l'instant.",
		"Gilt, solange Metall nicht auf Aus steht. Metall steht auf {}.",
		"Se aplica mientras el metal no est\u{e9} en No. Ahora est\u{e1} en {}.",
		"Vale finch\u{e9} il metallo non \u{e8} su No. Ora \u{e8} su {}.",
	],
	button: ["Switch Metal On", "Activer le m\u{e9}tal", "Metall einschalten", "Activar el metal", "Attiva il metallo"],
};
