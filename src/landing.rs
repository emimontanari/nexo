//! Public marketing landing page for `/`: hero, module-category catalog,
//! why-Nexo pitches, stats band, final CTA and footer.
//!
//! Pure static view — no auth, no server functions, no JavaScript: every
//! action is a real `<a>` link to `/acceso`. The visual language matches
//! the app shell: dark `slate-900 -> blue-900` gradients with blue-600
//! accents, mobile-first Tailwind utilities.

use leptos::prelude::*;

/// One catalog-category card. `available` marks the categories that
/// already ship modules today; the rest are on the roadmap.
#[derive(Clone, Copy)]
struct Category {
    emoji: &'static str,
    name: &'static str,
    description: &'static str,
    available: bool,
}

/// The eight module categories the platform grows into, module by module.
const CATEGORIES: [Category; 8] = [
    Category {
        emoji: "📁",
        name: "Gestión de RR. HH.",
        description: "Legajo digital, organigrama y políticas.",
        available: true,
    },
    Category {
        emoji: "🌴",
        name: "Vacaciones y Permisos",
        description: "Solicitudes con saldo y aprobaciones de manager.",
        available: true,
    },
    Category {
        emoji: "⚙️",
        name: "Operaciones",
        description: "Fichaje web, turnos semanales y control de jornada.",
        available: true,
    },
    Category {
        emoji: "🔐",
        name: "Plataforma",
        description: "Acceso con sesiones, roles y permisos por área.",
        available: true,
    },
    Category {
        emoji: "🗣️",
        name: "Comunicación Interna",
        description: "Muro interno con reacciones, comentarios y noticias.",
        available: true,
    },
    Category {
        emoji: "📈",
        name: "Desarrollo de Talento",
        description: "Aprendizaje, evaluaciones y objetivos.",
        available: false,
    },
    Category {
        emoji: "🎉",
        name: "Cultura y People Experience",
        description: "Reconocimientos con puntos, canjes y celebraciones.",
        available: true,
    },
    Category {
        emoji: "🤖",
        name: "Agentes con IA",
        description: "Asistentes para consultas y soporte interno.",
        available: false,
    },
];

/// (pitch line, explanation) pairs for the "Por qué Nexo" section.
const WHY_NEXO: [(&str, &str); 3] = [
    (
        "De tareas manuales a flujos aprobados",
        "Cada solicitud deja un rastro: quién pidió, quién aprobó y cuándo.",
    ),
    (
        "De canales dispersos a un solo lugar",
        "Los datos de tu gente viven juntos, con permisos por rol y por área.",
    ),
    (
        "De decisiones a ciegas a datos accionables",
        "Saldos, jornadas y turnos siempre visibles y exportables.",
    ),
];

/// (big number, small caption) pairs for the stats band.
const STATS: [(&str, &str); 4] = [
    ("8", "categorías de módulos"),
    ("7", "módulos en producción"),
    ("100%", "Rust (server y cliente)"),
    ("0", "papeles para tu equipo"),
];

/// Landing page for the public `/` route: the marketing view of the
/// module catalog the product is growing into.
#[component]
pub fn LandingPage() -> impl IntoView {
    view! {
        // Hero: full-viewport promise with a single sign-in CTA.
        <section class="min-h-screen bg-gradient-to-b from-slate-900 to-blue-900 text-white flex items-center justify-center px-6">
            <div class="max-w-3xl mx-auto text-center">
                <h1 class="text-3xl md:text-5xl font-bold tracking-tight">
                    "Todo tu equipo, conectado y gestionado en un solo lugar"
                </h1>
                <p class="mt-6 text-lg md:text-xl text-blue-100">
                    "Nexo reúne legajos, organigrama, vacaciones y permisos, fichaje y turnos en una plataforma 100% Rust — rápida, segura y mobile-first."
                </p>
                <a
                    href="/acceso"
                    class="mt-10 inline-block rounded-lg bg-blue-600 hover:bg-blue-700 px-8 py-3 text-lg font-semibold transition-colors"
                >
                    "Iniciar sesión"
                </a>
            </div>
        </section>
        // Catalog: the eight categories; shipped modules flagged green.
        <section class="bg-slate-50 py-16 md:py-24">
            <div class="max-w-6xl mx-auto px-4 md:px-6">
                <h2 class="text-center text-3xl md:text-5xl font-bold text-slate-900">
                    "Una plataforma, ocho categorías"
                </h2>
                <p class="mt-4 max-w-2xl mx-auto text-center text-slate-600">
                    "El catálogo crece módulo a módulo: el núcleo operativo ya está en producción y las demás categorías llegan por capas."
                </p>
                <div class="mt-10 md:mt-12 grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-4 md:gap-6">
                    <For each=move || CATEGORIES.to_vec() key=|category| category.name let:category>
                        <article class="flex flex-col rounded-2xl bg-white p-6 shadow-sm">
                            <span class="text-3xl" aria-hidden="true">{category.emoji}</span>
                            <h3 class="mt-3 text-lg font-semibold text-slate-900">{category.name}</h3>
                            <p class="mt-2 flex-1 text-sm text-slate-600">{category.description}</p>
                            {if category.available {
                                view! {
                                    <span class="mt-4 self-start rounded-full bg-green-100 text-green-700 px-3 py-1 text-xs font-medium">
                                        "Disponible hoy"
                                    </span>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <span class="mt-4 self-start rounded-full bg-slate-100 text-slate-500 px-3 py-1 text-xs font-medium">
                                        "En el roadmap"
                                    </span>
                                }
                                .into_any()
                            }}
                        </article>
                    </For>
                </div>
            </div>
        </section>
        // Why Nexo: three pitches echoing the product's direction.
        <section class="bg-white py-16 md:py-24">
            <div class="max-w-6xl mx-auto px-4 md:px-6">
                <h2 class="text-center text-3xl md:text-5xl font-bold text-slate-900">
                    "Por qué Nexo"
                </h2>
                <div class="mt-10 md:mt-12 grid grid-cols-1 md:grid-cols-3 gap-4 md:gap-6">
                    <For each=move || WHY_NEXO.to_vec() key=|pitch| pitch.0 let:pitch>
                        <article class="rounded-2xl border border-slate-200 p-6">
                            <h3 class="text-lg font-semibold text-slate-900">{pitch.0}</h3>
                            <p class="mt-2 text-sm text-slate-600">{pitch.1}</p>
                        </article>
                    </For>
                </div>
            </div>
        </section>
        // Stats band: four numbers that size the platform today.
        <section class="bg-blue-900 py-16 md:py-24">
            <div class="max-w-6xl mx-auto px-4 md:px-6 grid grid-cols-2 lg:grid-cols-4 gap-8 md:gap-12">
                <For each=move || STATS.to_vec() key=|stat| stat.0 let:stat>
                    <div class="text-center">
                        <p class="text-3xl md:text-5xl font-bold text-white">{stat.0}</p>
                        <p class="mt-2 text-sm text-blue-100">{stat.1}</p>
                    </div>
                </For>
            </div>
        </section>
        // Final CTA on the hero gradient.
        <section class="bg-gradient-to-b from-slate-900 to-blue-900 text-white py-16 md:py-24">
            <div class="max-w-3xl mx-auto px-4 md:px-6 text-center">
                <h2 class="text-3xl md:text-5xl font-bold tracking-tight">
                    "Empezá a ordenar tus recursos humanos hoy."
                </h2>
                <a
                    href="/acceso"
                    class="mt-8 inline-block rounded-lg bg-blue-600 hover:bg-blue-700 px-8 py-3 text-lg font-semibold transition-colors"
                >
                    "Iniciar sesión"
                </a>
            </div>
        </section>
        // Footer: brand, tagline and the sign-in link.
        <footer class="bg-slate-900">
            <div class="max-w-6xl mx-auto px-4 md:px-6 py-8 flex flex-col md:flex-row items-center justify-between gap-4">
                <p class="text-sm text-blue-100 text-center md:text-left">
                    <span class="font-bold text-white">"Nexo"</span>
                    <span class="ml-2">"Plataforma de recursos humanos · 100% Rust"</span>
                </p>
                <a href="/acceso" class="text-sm font-medium text-blue-300 hover:text-blue-200">
                    "Iniciar sesión"
                </a>
            </div>
        </footer>
    }
}
