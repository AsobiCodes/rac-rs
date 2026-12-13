//! New garage sheets, in roster order. Coordinates are in the paper's 1024 x 768 drawing area.
use super::canvas::{Pen, P};
use super::fans_b::{name_line, thanks};
use super::hand::Hand;
use super::people::{kid, ship};
use super::shapes::{self, ink, ring, BLACK, BLUE, BROWN, GREEN, LBLUE, ORANGE, PINK, PURPLE, RED, YELLOW};

type Colour = [f32; 3];

fn fill(h: &mut Hand, p: &[P], col: Colour) {
	h.colour_in(p, col, true);
	h.outline(p, &ink());
}

fn oval(h: &mut Hand, p: P, w: f32, ht: f32, col: Colour) {
	fill(h, &ring(p, w, ht, 24), col);
}

fn smile(h: &mut Hand, x: f32, y: f32, s: f32) {
	for d in [-1.0, 1.0] {
		h.dot((x + d * s * 0.4, y - 0.2 * s), s * 0.09, &ink());
	}
	h.arc((x, y + 0.05 * s), s * 0.42, s * 0.34, 0.15, 3.0, &ink());
}

fn sky(h: &mut Hand) {
	shapes::sun(h, (127., 237.), 57.);
	shapes::cloud(h, (835., 204.), 208.);
	shapes::grass(h, 55., 963., 644.);
}

fn stars(h: &mut Hand) {
	for (x, y, r, c) in [
		(95., 255., 49., YELLOW),
		(208., 512., 36., PINK),
		(863., 198., 45., ORANGE),
		(928., 473., 32., BLUE),
		(737., 561., 44., YELLOW),
	] {
		shapes::star(h, (x, y), r, c);
	}
}

fn page(h: &mut Hand, name: &str, scene: fn(&mut Hand)) -> Vec<String> {
	let title = name_line(h, name, &[BLUE, RED, GREEN, ORANGE, PURPLE]);
	scene(h);
	vec![title, thanks(h, &[RED, PURPLE, BLUE, ORANGE])]
}

pub fn kite(h: &mut Hand) -> Vec<String> {
	page(h, "Sakkechu99", |h| {
		sky(h);
		kid(h, (302., 396.), 1.16, RED, BROWN, (164., 462.), (411., 384.));
		h.curve(&[(411., 384.), (544., 359.), (613., 303.), (663., 272.)], &ink());
		fill(h, &[(663., 153.), (798., 239.), (666., 400.), (527., 241.)], YELLOW);
		fill(h, &[(663., 153.), (798., 239.), (663., 242.), (527., 241.)], RED);
		h.line((663., 153.), (666., 400.), &ink());
		h.curve(&[(666., 400.), (699., 475.), (850., 488.), (889., 574.)], &Pen::ink(BLUE).width(6.));
		for (x, y) in [(696., 464.), (826., 479.), (878., 544.)] {
			fill(
				h,
				&[(x - 28., y - 17.), (x + 26., y + 18.), (x + 27., y - 19.), (x - 28., y + 16.)],
				PINK,
			);
		}
	})
}

pub fn sail(h: &mut Hand) -> Vec<String> {
	page(h, "Vagelis Kokkalis", |h| {
		shapes::sun(h, (822., 277.), 77.);
		shapes::cloud(h, (197., 235.), 224.);
		fill(h, &[(185., 475.), (830., 474.), (701., 577.), (309., 577.)], BROWN);
		h.line((485., 168.), (489., 475.), &ink());
		fill(h, &[(459., 203.), (219., 445.), (461., 443.)], RED);
		fill(h, &[(512., 186.), (515., 445.), (757., 447.)], YELLOW);
		shapes::heart(h, (586., 363.), 45.);
		for i in 0..3 {
			for x in 0..9 {
				h.arc(
					(110. + 100. * x as f32, 558. + i as f32 * 32.),
					50.,
					30.,
					0.,
					3.14,
					&Pen::ink(BLUE).width(9.),
				);
			}
		}
	})
}

pub fn monkey(h: &mut Hand) -> Vec<String> {
	page(h, "AFFENGURKENJEANS", |h| {
		sky(h);
		for x in [316., 708.] {
			oval(h, (x, 382.), 71., 86., BROWN);
			oval(h, (x, 382.), 42., 49., PINK);
		}
		oval(h, (510., 380.), 197., 189., BROWN);
		for x in [451., 566.] {
			oval(h, (x, 369.), 85., 101., YELLOW);
		}
		oval(h, (510., 466.), 131., 79., ORANGE);
		smile(h, 509., 412., 147.);
		for x in [494., 524.] {
			h.dot((x, 443.), 6., &ink());
		}
		h.arc((824., 422.), 111., 126., 0., 2.74, &Pen::ink(YELLOW).width(32.));
	})
}

pub fn night(h: &mut Hand) -> Vec<String> {
	page(h, "Bed Light", |h| {
		stars(h);
		oval(h, (505., 568.), 146., 33., PURPLE);
		h.path(&[(504., 559.), (406., 386.), (575., 237.)], &Pen::ink(BLUE).width(27.));
		for p in [(406., 386.), (575., 237.)] {
			oval(h, p, 30., 30., LBLUE);
		}
		oval(h, (663., 359.), 56., 62., YELLOW);
		fill(h, &[(537., 276.), (613., 191.), (767., 278.), (609., 421.)], RED);
		for i in 0..4 {
			let x = 667. + 42. * i as f32;
			h.line(
				(x, 451. - i as f32 * 35.),
				(x + 55., 512. - i as f32 * 35.),
				&Pen::ink(ORANGE).width(11.),
			);
		}
	})
}

pub fn guitar(h: &mut Hand) -> Vec<String> {
	page(h, "Rob", |h| {
		stars(h);
		h.line((461., 434.), (755., 206.), &Pen::ink(BROWN).width(65.));
		oval(h, (371., 479.), 123., 114., RED);
		oval(h, (471., 401.), 88., 88., ORANGE);
		oval(h, (460., 411.), 43., 44., BLACK);
		for i in [-10., 0., 10.] {
			h.line((352., 493. + i), (760., 202. + i), &Pen::ink(YELLOW).width(4.));
		}
		for (x, y) in [(208., 322.), (343., 243.), (732., 415.)] {
			oval(h, (x, y), 24., 16., PURPLE);
			h.path(
				&[(x + 20., y), (x + 18., y - 74.), (x + 61., y - 51.)],
				&Pen::ink(PURPLE).width(10.),
			);
		}
	})
}

pub fn rocket(h: &mut Hand) -> Vec<String> {
	page(h, "Tyler", |h| {
		stars(h);
		fill(h, &[(450., 480.), (511., 639.), (575., 481.)], ORANGE);
		fill(h, &[(415., 356.), (330., 526.), (516., 467.), (696., 531.), (612., 356.)], RED);
		oval(h, (512., 330.), 107., 179., LBLUE);
		fill(h, &[(424., 236.), (513., 140.), (602., 238.)], RED);
		oval(h, (513., 336.), 58., 58., BLUE);
		oval(h, (496., 319.), 18., 18., YELLOW);
	})
}

pub fn comet(h: &mut Hand) -> Vec<String> {
	page(h, "S", |h| {
		stars(h);
		for (i, c) in [PURPLE, BLUE, GREEN, YELLOW, ORANGE, RED].into_iter().enumerate() {
			let y = i as f32 * 23.;
			h.curve(
				&[(152., 331. + y), (267., 269. + y), (480., 447. + y), (692., 353. + y)],
				&Pen::ink(c).width(24.),
			);
		}
		shapes::star(h, (702., 356.), 158., YELLOW);
		smile(h, 702., 353., 93.);
	})
}

pub fn crystals(h: &mut Hand) -> Vec<String> {
	page(h, "CrystalFissure", |h| {
		stars(h);
		for (x, y, c) in [(318., 311., LBLUE), (674., 260., PINK), (507., 156., PURPLE)] {
			fill(
				h,
				&[(x - 88., y + 87.), (x, y), (x + 92., y + 87.), (x + 68., 553.), (x - 74., 560.)],
				c,
			);
			fill(
				h,
				&[(x, y), (x + 92., y + 87.), (x + 68., 553.), (x + 22., 486.), (x + 24., y + 105.)],
				BLUE,
			);
			h.path(&[(x - 88., y + 87.), (x + 24., y + 105.), (x + 92., y + 87.)], &ink());
			h.line((x - 52., y + 137.), (x - 51., y + 205.), &Pen::ink(YELLOW).width(10.));
		}
	})
}

pub fn kindness(h: &mut Hand) -> Vec<String> {
	page(h, "You are a good man", |h| {
		sky(h);
		kid(h, (279., 381.), 1.24, BLUE, BROWN, (151., 430.), (420., 426.));
		kid(h, (737., 378.), 1.25, GREEN, YELLOW, (597., 427.), (881., 388.));
		shapes::heart(h, (511., 333.), 136.);
		for x in [346., 685.] {
			shapes::heart(h, (x, 214.), 38.);
		}
	})
}

pub fn shepherd(h: &mut Hand) -> Vec<String> {
	page(h, "AlexShepard", |h| {
		sky(h);
		kid(h, (326., 352.), 1.36, GREEN, BROWN, (169., 353.), (472., 427.));
		h.line((171., 274.), (176., 623.), &Pen::ink(BROWN).width(12.));
		for x in [581., 752.] {
			for dx in [0., 33.] {
				h.line((x + dx, 502.), (x + dx, 615.), &Pen::ink(BLACK).width(15.));
			}
		}
		for p in [(598., 474.), (643., 429.), (712., 435.), (767., 479.), (693., 498.), (625., 512.)] {
			oval(h, p, 66., 61., LBLUE);
		}
		oval(h, (796., 425.), 73., 77., BROWN);
		smile(h, 796., 428., 71.);
	})
}

pub fn orbit(h: &mut Hand) -> Vec<String> {
	page(h, "Yuri Solomon", |h| {
		shapes::planet(h, (668., 398.), 154., PURPLE);
		ship(h, (304., 273.), 1.28);
		shapes::star(h, (144., 453.), 54., YELLOW);
		shapes::star(h, (402., 577.), 41., ORANGE);
		shapes::star(h, (837., 203.), 44., RED);
		for i in 0..4 {
			shapes::bolt(h, (254. + i as f32 * 71., 398. + i as f32 * 39.), 24.);
		}
	})
}

pub fn garden(h: &mut Hand) -> Vec<String> {
	page(h, "yidg", |h| {
		sky(h);
		for (x, y, c) in [(265., 419., RED), (508., 280., PURPLE), (760., 399., PINK)] {
			h.line((x, y), (x + 7., 634.), &Pen::ink(GREEN).width(14.));
			oval(h, (x + 58., 556.), 51., 21., GREEN);
			for i in 0..7 {
				let a = i as f32 * 0.898;
				oval(h, (x + super::rng::sin(a) * 78., y + super::rng::cos(a) * 78.), 35., 37., c);
			}
			oval(h, (x, y), 66., 67., YELLOW);
			smile(h, x, y, 60.);
		}
	})
}

pub fn deer(h: &mut Hand) -> Vec<String> {
	page(h, "Daino Selvatico", |h| {
		sky(h);
		for d in [-1., 1.] {
			let x = 510. + d * 116.;
			let pen = Pen::ink(BROWN).width(17.);
			h.path(&[(x, 387.), (x + d * 74., 292.), (x + d * 98., 170.)], &pen);
			h.path(&[(x + d * 145., 223.), (x + d * 74., 292.), (x + d * 19., 208.)], &pen);
			oval(h, (x + d * 57., 364.), 75., 41., BROWN);
		}
		oval(h, (510., 457.), 160., 151., BROWN);
		oval(h, (511., 515.), 96., 66., YELLOW);
		smile(h, 511., 474., 140.);
		oval(h, (510., 494.), 34., 23., BLACK);
	})
}

pub fn robot(h: &mut Hand) -> Vec<String> {
	page(h, "robotboy280", |h| {
		stars(h);
		h.line((510., 187.), (510., 258.), &ink());
		oval(h, (510., 175.), 24., 23., RED);
		for d in [-1., 1.] {
			h.path(
				&[(505. + d * 105., 456.), (505. + d * 193., 480.), (505. + d * 239., 368.)],
				&Pen::ink(BLUE).width(25.),
			);
			oval(h, (505. + d * 239., 368.), 28., 31., ORANGE);
			oval(h, (505. + d * 60., 583.), 46., 34., BLACK);
		}
		fill(h, &[(390., 385.), (628., 387.), (615., 552.), (401., 550.)], LBLUE);
		fill(h, &[(348., 240.), (671., 243.), (668., 402.), (351., 396.)], GREEN);
		smile(h, 510., 316., 131.);
		shapes::heart(h, (510., 469.), 58.);
	})
}

pub fn wrench(h: &mut Hand) -> Vec<String> {
	page(h, "lombax", |h| {
		stars(h);
		shapes::wrench(h, (331., 537.), (657., 250.), 47., LBLUE);
		shapes::wrench(h, (682., 531.), (356., 252.), 44., ORANGE);
		shapes::bolt(h, (510., 393.), 82.);
	})
}

pub fn balloon(h: &mut Hand) -> Vec<String> {
	page(h, "ShallaCfw", |h| {
		sky(h);
		for x in [449., 577.] {
			h.line((x, 396.), (x, 536.), &ink());
		}
		oval(h, (512., 300.), 164., 157., RED);
		oval(h, (512., 300.), 103., 156., YELLOW);
		oval(h, (512., 300.), 49., 156., BLUE);
		fill(h, &[(417., 509.), (606., 511.), (581., 603.), (439., 601.)], BROWN);
		shapes::heart(h, (511., 551.), 36.);
		shapes::cloud(h, (211., 448.), 241.);
		shapes::cloud(h, (815., 364.), 189.);
	})
}
