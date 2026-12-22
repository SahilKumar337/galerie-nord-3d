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
        title: "First Vlog",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Personal Vlog",
        room: "Vlog 01",
        note: "",
        image_url: "/artworks/vlog-01.jpg",
        aspect: 1.56,
        category: Category::Glass,
        tint_rgb: [0.96, 0.64, 0.28],
        secondary_tint_rgb: [0.34, 0.48, 0.72],
    },
    PlateWork {
        number: "02",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "03",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Stone,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "04",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "05",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Metal,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "06",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "07",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Glass,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "08",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Textile,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "09",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Metal,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "10",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Textile,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "11",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Stone,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
    },
    PlateWork {
        number: "12",
        title: "Coming Soon",
        artist: "Divyadeep Mishra",
        year: "2026",
        dimensions: "",
        medium: "Upcoming Vlog",
        room: "Coming Soon",
        note: "",
        image_url: "/artworks/coming-soon.svg",
        aspect: 1.3333,
        category: Category::Stone,
        tint_rgb: [0.84, 0.87, 0.92],
        secondary_tint_rgb: [0.68, 0.73, 0.82],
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
        image_url: "/developers/dev-02.jpg",
        aspect: 0.8,
        tint_rgb: [0.26, 0.62, 0.94],
        secondary_tint_rgb: [0.58, 0.44, 0.92],
    },
    DeveloperProfile {
        number: "03",
        name: "Aniket Gupta",
        role: "Systems & Experience",
        note: "Engineered seamless delivery, responsiveness, and dependable performance across every screen.",
        image_url: "/developers/dev-03.jpg",
        aspect: 0.8,
        tint_rgb: [0.20, 0.78, 0.56],
        secondary_tint_rgb: [0.92, 0.70, 0.34],
    },
];
