/// Curated 12-plate exhibition archive spanning stone, metal, optical glass, and textile studies.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    All,
    Stone,
    Metal,
    Glass,
    Textile,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::All => "All",
            Category::Stone => "Stone",
            Category::Metal => "Metal",
            Category::Glass => "Optics",
            Category::Textile => "Light & Silk",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Category::All => "all",
            Category::Stone => "stone",
            Category::Metal => "metal",
            Category::Glass => "optics",
            Category::Textile => "textile",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "stone" => Category::Stone,
            "metal" => Category::Metal,
            "optics" => Category::Glass,
            "textile" => Category::Textile,
            _ => Category::All,
        }
    }
}

#[derive(Clone, Copy)]
pub struct PlateWork {
    pub number: &'static str,
    pub title: &'static str,
    pub artist: &'static str,
    pub year: &'static str,
    pub dimensions: &'static str,
    pub medium: &'static str,
    pub room: &'static str,
    pub note: &'static str,
    pub image_url: &'static str,
    pub aspect: f32, // natural width / height
    pub category: Category,
    pub tint_rgb: [f32; 3],
    pub secondary_tint_rgb: [f32; 3],
}

pub const EXHIBITION_WORKS: &[PlateWork] = &[
    PlateWork {
        number: "01",
        title: "Cadmium Amber Prism",
        artist: "Soren Hald",
        year: "2026",
        dimensions: "120 × 90 cm",
        medium: "Cast cadmium optical glass on dark graphite plinth",
        room: "Solar Atrium",
        note: "Thick cast amber slab splitting afternoon gallery daylight into liquid vermilion and gold caustics.",
        image_url: "/artworks/plate-09.jpg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.98, 0.48, 0.10],
        secondary_tint_rgb: [0.26, 0.56, 0.96],
    },
    PlateWork {
        number: "02",
        title: "Crystalline Flora Study",
        artist: "Klara Lind",
        year: "2026",
        dimensions: "120 × 90 cm",
        medium: "Borosilicate blown glass macro composition",
        room: "Optical Pavilion",
        note: "Suspended ice-blue glass petals ringed by free-floating liquid beads in obsidian light.",
        image_url: "/artworks/plate-10.jpg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.22, 0.66, 0.98],
        secondary_tint_rgb: [0.58, 0.44, 0.96],
    },
    PlateWork {
        number: "03",
        title: "Basalt Monolith IV",
        artist: "Henrik Lindqvist",
        year: "2025",
        dimensions: "140 × 175 cm",
        medium: "Archival pigment print on baryta cotton rag",
        room: "West Threshold",
        note: "Carved volcanic stone rising out of obsidian water under a single low tungsten graze.",
        image_url: "/artworks/plate-01.jpg",
        aspect: 0.8,
        category: Category::Stone,
        tint_rgb: [0.94, 0.56, 0.22],
        secondary_tint_rgb: [0.28, 0.46, 0.84],
    },
    PlateWork {
        number: "04",
        title: "Dichroic Emerald Intersection",
        artist: "Claire Morel",
        year: "2026",
        dimensions: "135 × 101 cm",
        medium: "Beveled laminated emerald optical planes",
        room: "Refraction Vault",
        note: "Intersecting beveled glass sheets projecting spectral caustic ribbons across raw architectural concrete.",
        image_url: "/artworks/plate-11.jpg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.16, 0.84, 0.60],
        secondary_tint_rgb: [0.96, 0.72, 0.34],
    },
    PlateWork {
        number: "05",
        title: "Burnished Vessel No. 7",
        artist: "Sora Takahashi",
        year: "2025",
        dimensions: "120 × 150 cm",
        medium: "Selenium-toned gelatin silver & copper leaf",
        room: "West Threshold",
        note: "Hand-hammered patinated bronze caught at the edge where deep shadow meets warm gold rim light.",
        image_url: "/artworks/plate-02.jpg",
        aspect: 0.8,
        category: Category::Metal,
        tint_rgb: [0.94, 0.62, 0.28],
        secondary_tint_rgb: [0.34, 0.52, 0.88],
    },
    PlateWork {
        number: "06",
        title: "Prismatic Crystal Lens",
        artist: "Henrik Vester",
        year: "2026",
        dimensions: "120 × 90 cm",
        medium: "Ground crown glass lens on cobalt stone & travertine",
        room: "Optical Pavilion",
        note: "Pure plano-convex lens resting beside triangular flint glass, splitting sunlight into pure spectrum.",
        image_url: "/artworks/plate-12.jpg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.24, 0.54, 0.96],
        secondary_tint_rgb: [0.96, 0.68, 0.26],
    },
    PlateWork {
        number: "07",
        title: "Fluted Glass Equilibrium",
        artist: "Claire Morel",
        year: "2026",
        dimensions: "135 × 168 cm",
        medium: "Optical chromogenic plate, edition of 5",
        room: "Refraction Vault",
        note: "Stacked cast-glass blocks splitting a single silver shaft into cool azure refractions.",
        image_url: "/artworks/plate-03.jpg",
        aspect: 0.8,
        category: Category::Glass,
        tint_rgb: [0.24, 0.70, 0.88],
        secondary_tint_rgb: [0.92, 0.68, 0.50],
    },
    PlateWork {
        number: "08",
        title: "Suspended Silk Fold",
        artist: "Maren Lindholm",
        year: "2025",
        dimensions: "130 × 162 cm",
        medium: "Large-format indigo textile study on aluminium",
        room: "Tension Gallery",
        note: "Weighted raw indigo silk held aloft in dark air, revealing weave geometry under zenith illumination.",
        image_url: "/artworks/plate-05.jpg",
        aspect: 0.8,
        category: Category::Textile,
        tint_rgb: [0.18, 0.19, 0.20],
        secondary_tint_rgb: [0.80, 0.76, 0.72],
    },
    PlateWork {
        number: "09",
        title: "Charred Cedar & Brass",
        artist: "Kenji Watanabe",
        year: "2026",
        dimensions: "125 × 156 cm",
        medium: "Yakisugi joinery documentation on matte rag",
        room: "Tension Gallery",
        note: "Interlocking blackened cedar beams tensioned by a single machined antique-brass meridian rod.",
        image_url: "/artworks/plate-06.jpg",
        aspect: 0.8,
        category: Category::Metal,
        tint_rgb: [0.94, 0.62, 0.24],
        secondary_tint_rgb: [0.30, 0.46, 0.74],
    },
    PlateWork {
        number: "10",
        title: "Mezzotint Horizon",
        artist: "Tomas Alverez",
        year: "2024",
        dimensions: "160 × 200 cm",
        medium: "Hand-rocked copperplate mezzotint & silver print",
        room: "Refraction Vault",
        note: "Velvet nocturnal swell where tonal values are burnished gently backward out of pure black.",
        image_url: "/artworks/plate-04.jpg",
        aspect: 0.8,
        category: Category::Textile,
        tint_rgb: [0.22, 0.23, 0.25],
        secondary_tint_rgb: [0.82, 0.80, 0.77],
    },
    PlateWork {
        number: "11",
        title: "Caldera Ridge Nocturne",
        artist: "Elena Vestergaard",
        year: "2025",
        dimensions: "150 × 187 cm",
        medium: "Aerial carbon pigment print, museum acrylic mount",
        room: "Oculus Rotunda",
        note: "Mineral ochre striations and silver frost cutting across blackened volcanic ash ridges.",
        image_url: "/artworks/plate-07.jpg",
        aspect: 0.8,
        category: Category::Stone,
        tint_rgb: [0.86, 0.54, 0.26],
        secondary_tint_rgb: [0.34, 0.50, 0.76],
    },
    PlateWork {
        number: "12",
        title: "Oculus Shaft, 17:40",
        artist: "Lukas Baumgartner",
        year: "2026",
        dimensions: "160 × 200 cm",
        medium: "Architectural daylight study on archival cotton",
        room: "Oculus Rotunda",
        note: "One sharp diagonal beam slicing across raw concrete onto honed basalt stone at dusk.",
        image_url: "/artworks/plate-08.jpg",
        aspect: 0.8,
        category: Category::Stone,
        tint_rgb: [0.96, 0.66, 0.26],
        secondary_tint_rgb: [0.32, 0.54, 0.86],
    },
];

pub fn count_in_category(cat: Category) -> usize {
    if cat == Category::All {
        return EXHIBITION_WORKS.len();
    }
    EXHIBITION_WORKS.iter().filter(|w| w.category == cat).count()
}

#[derive(Clone, Copy)]
pub struct DeveloperProfile {
    pub number: &'static str,
    pub name: &'static str,
    pub role: &'static str,
    pub note: &'static str,
    pub image_url: &'static str,
    pub aspect: f32,
    pub tint_rgb: [f32; 3],
    pub secondary_tint_rgb: [f32; 3],
}

pub const DEVELOPER_TEAM: &[DeveloperProfile] = &[
    DeveloperProfile {
        number: "01",
        name: "Divyadeep Mishra",
        role: "Creator & Vision",
        note: "Built as a quiet, private sanctuary for personal blogs and visual essays—made for our special ones, free from algorithms, ads, and social noise.",
        image_url: "/developers/dev-01.jpg",
        aspect: 0.8,
        tint_rgb: [0.94, 0.58, 0.22],
        secondary_tint_rgb: [0.28, 0.50, 0.86],
    },
    DeveloperProfile {
        number: "02",
        name: "Sahil Kumar",
        role: "3D Spatial & Optical Architecture",
        note: "Crafted the spatial refraction stage, tactile glass physics, and sculptural exhibition flow.",
        image_url: "/developers/dev-02.svg",
        aspect: 0.8,
        tint_rgb: [0.26, 0.62, 0.94],
        secondary_tint_rgb: [0.58, 0.44, 0.92],
    },
    DeveloperProfile {
        number: "03",
        name: "Aniket Gupta",
        role: "Systems & Experience",
        note: "Engineered seamless delivery, responsiveness, and dependable performance across every screen.",
        image_url: "/developers/dev-03.svg",
        aspect: 0.8,
        tint_rgb: [0.20, 0.78, 0.56],
        secondary_tint_rgb: [0.92, 0.70, 0.34],
    },
];
