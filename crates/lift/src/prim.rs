//! The drawn output of a recipe: lines, polylines, circles and arcs in metres.
//!
//! Every primitive carries the part of the machine it belongs to (`Part`, which a later layer
//! can map to layers or colours) and the named piece it draws (`Piece`, so a test or a reader
//! can ask "is there a hook block?" without guessing from shapes).

use cadcraft_geom::Vec2;

/// The part of a lift object a primitive belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Chassis,
    Outrigger,
    Superstructure,
    Boom,
    Jib,
    Counterweight,
    Superlift,
    Hook,
    Load,
    Rigging,
    Site,
}

impl Part {
    /// A stable lower-case name, for files and attributes.
    pub fn name(self) -> &'static str {
        match self {
            Part::Chassis => "chassis",
            Part::Outrigger => "outrigger",
            Part::Superstructure => "superstructure",
            Part::Boom => "boom",
            Part::Jib => "jib",
            Part::Counterweight => "counterweight",
            Part::Superlift => "superlift",
            Part::Hook => "hook",
            Part::Load => "load",
            Part::Rigging => "rigging",
            Part::Site => "site",
        }
    }
}

/// The named piece a primitive draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    // chassis
    CarrierBody,
    DriverCab,
    Wheel,
    Hub,
    Track,
    TrackWheel,
    Carbody,
    /// The crane subframe on a truck's rear deck.
    SubFrame,
    /// The pick-and-carry's front body (front axle, driver cab), turned by the articulation.
    FrontBody,
    /// The pick-and-carry's rear body (engine, rear axle, counterweight, boom foot).
    RearBody,
    /// The pick-and-carry's articulation joint between its two bodies.
    Articulation,
    // outriggers
    OutriggerBeam,
    OutriggerJack,
    OutriggerPad,
    Mat,
    /// The truck-mounted crane's single front support jack.
    FrontJack,
    /// A spider leg, hinge to pad.
    Leg,
    // superstructure
    House,
    CraneCab,
    AFrame,
    // counterweight
    Slab,
    /// A carbody ballast block on a lattice crawler's carbody.
    CarbodyWeight,
    // superlift
    /// The superlift mast behind the boom foot.
    SuperliftMast,
    /// The superlift ballast tray on the ground.
    SuperliftTray,
    /// The superlift ballast wagon (the tray on wheels).
    SuperliftWagon,
    /// A superlift pendant or tie: mast top to boom head, mast top to tray, or a guying stay.
    SuperliftPendant,
    /// The wagon's guide bar back to the house.
    WagonBar,
    /// An all-terrain's boom guying frame: the struts standing off the base section.
    GuyingFrame,
    // boom
    BoomSection,
    Chord,
    Lacing,
    Pendant,
    BoomHead,
    FootPin,
    // jib
    /// A jib's lattice chord.
    JibChord,
    /// The lacing between a jib's chords.
    JibLacing,
    /// A strut at the boom head: the fixed fly's strut, or a luffing jib's mast leg.
    JibStrut,
    /// The stay from a fly jib's strut to its tip.
    JibStay,
    /// A luffing jib's pendant: from its mast to the jib head, or back down the boom.
    JibPendant,
    /// A swing-away jib's folding hinge at the boom head.
    JibHinge,
    // hook
    HoistLine,
    HookBlock,
    Hook,
    // loads, rigging and site objects
    Outline,
    /// A mast chord (tower and mobile tower).
    Mast,
    /// The lacing between a lattice mast's chords.
    MastLacing,
    /// A tower crane's cross frame: the base beams and their feet.
    CrossFrame,
    /// The trolley running on a tower jib, the hoist line hanging from it.
    Trolley,
    /// A tower crane's counter-jib, carrying the ballast.
    CounterJib,
    /// The slewing unit at a tower's mast top.
    SlewingUnit,
    /// The hinge where a mobile tower's mast folds.
    MastHinge,
    Sling,
    Shackle,
    Beam,
}

/// One drawn primitive. Coordinates are metres; arcs run counter-clockwise from `start` to
/// `end` (radians, `end > start`). `part` is the machine part (what a later layer maps to
/// layers or colours); `piece` names what is drawn, beyond the part, so callers and tests can
/// find a named piece such as the hook block or a pendant.
#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Line { a: Vec2, b: Vec2, part: Part, piece: Piece },
    Polyline { pts: Vec<Vec2>, closed: bool, part: Part, piece: Piece },
    Circle { c: Vec2, r: f64, part: Part, piece: Piece },
    Arc { c: Vec2, r: f64, start: f64, end: f64, part: Part, piece: Piece },
}

impl Prim {
    pub fn part(&self) -> Part {
        match self {
            Prim::Line { part, .. } | Prim::Polyline { part, .. } | Prim::Circle { part, .. } | Prim::Arc { part, .. } => *part,
        }
    }

    pub fn piece(&self) -> Piece {
        match self {
            Prim::Line { piece, .. } | Prim::Polyline { piece, .. } | Prim::Circle { piece, .. } | Prim::Arc { piece, .. } => *piece,
        }
    }

    /// The defining points: line ends, polyline vertices, circle and arc centres.
    pub fn points(&self) -> Vec<Vec2> {
        match self {
            Prim::Line { a, b, .. } => vec![*a, *b],
            Prim::Polyline { pts, .. } => pts.clone(),
            Prim::Circle { c, .. } | Prim::Arc { c, .. } => vec![*c],
        }
    }

    /// The lowest y the primitive reaches (a circle or arc counts its whole circle).
    pub fn min_y(&self) -> f64 {
        match self {
            Prim::Circle { c, r, .. } | Prim::Arc { c, r, .. } => c.y - r,
            _ => self.points().iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
        }
    }

    /// Mirrored left to right about x = 0.
    pub fn mirrored_x(self) -> Prim {
        let m = |p: Vec2| Vec2::new(-p.x, p.y);
        match self {
            Prim::Line { a, b, part, piece } => Prim::Line { a: m(a), b: m(b), part, piece },
            Prim::Polyline { pts, closed, part, piece } => Prim::Polyline { pts: pts.into_iter().map(m).collect(), closed, part, piece },
            Prim::Circle { c, r, part, piece } => Prim::Circle { c: m(c), r, part, piece },
            // A counter-clockwise arc from s to e, mirrored, runs counter-clockwise from π−e to π−s.
            Prim::Arc { c, r, start, end, part, piece } => {
                Prim::Arc { c: m(c), r, start: std::f64::consts::PI - end, end: std::f64::consts::PI - start, part, piece }
            }
        }
    }

    /// Rotated counter-clockwise about the origin by `a` radians.
    pub fn rotated(self, a: f64) -> Prim {
        let r = |p: Vec2| p.rotate(a);
        match self {
            Prim::Line { a: p, b, part, piece } => Prim::Line { a: r(p), b: r(b), part, piece },
            Prim::Polyline { pts, closed, part, piece } => Prim::Polyline { pts: pts.into_iter().map(r).collect(), closed, part, piece },
            Prim::Circle { c, r: rad, part, piece } => Prim::Circle { c: r(c), r: rad, part, piece },
            Prim::Arc { c, r: rad, start, end, part, piece } => Prim::Arc { c: r(c), r: rad, start: start + a, end: end + a, part, piece },
        }
    }
}

/// Collects primitives for one part at a time.
pub(crate) struct Sink {
    pub prims: Vec<Prim>,
    part: Part,
}

impl Sink {
    pub fn new(part: Part) -> Sink {
        Sink { prims: Vec::new(), part }
    }

    /// Following primitives belong to `part`.
    pub fn part(&mut self, part: Part) -> &mut Sink {
        self.part = part;
        self
    }

    pub fn line(&mut self, piece: Piece, a: Vec2, b: Vec2) -> &mut Sink {
        self.prims.push(Prim::Line { a, b, part: self.part, piece });
        self
    }

    pub fn poly(&mut self, piece: Piece, pts: Vec<Vec2>, closed: bool) -> &mut Sink {
        self.prims.push(Prim::Polyline { pts, closed, part: self.part, piece });
        self
    }

    /// An axis-aligned rectangle between two corners, as a closed polyline.
    pub fn rect(&mut self, piece: Piece, x0: f64, y0: f64, x1: f64, y1: f64) -> &mut Sink {
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let (ya, yb) = (y0.min(y1), y0.max(y1));
        let pts = vec![Vec2::new(xa, ya), Vec2::new(xb, ya), Vec2::new(xb, yb), Vec2::new(xa, yb)];
        self.poly(piece, pts, true)
    }

    pub fn circle(&mut self, piece: Piece, c: Vec2, r: f64) -> &mut Sink {
        self.prims.push(Prim::Circle { c, r, part: self.part, piece });
        self
    }

    pub fn arc(&mut self, piece: Piece, c: Vec2, r: f64, start: f64, end: f64) -> &mut Sink {
        self.prims.push(Prim::Arc { c, r, start, end, part: self.part, piece });
        self
    }
}
