# Roadmap e ideas

Ideas y follow-ups acumulados del desarrollo, abiertos a discusión. Cada sección
marca de dónde salió la idea. Este documento es el backlog vivo del proyecto; cada sección tiene su issue espejo en GitHub.

## Inspirado en Laravel Rust (análisis 2026-12-02) → [Issue #1](https://github.com/emimontanari/nexo/issues/1)

> Laravel Rust (laravel.com/rust) es un framework full-stack sobre el mismo Tokio+Axum
> nuestro. No lo adoptamos (nos forzaría a abandonar Leptos y el "100% Rust" en el
> cliente), pero su lista de batteries es un catálogo de ideas para robar.

- [ ] **Workflows durables / scheduler** — saludos automáticos de cumpleaños y
      aniversarios (hoy el "Saludar en el muro" es manual a propósito), publicaciones
      programadas de noticias (el catálogo de Humand las nombra). Implementación
      posible: tabla de jobs + `tokio::time`, o un modelo checkpointed estilo workflow.
- [ ] **Broadcasting / WebSockets** — chat en tiempo real del catálogo, notificaciones
      live (ej. axum-ws + eventos por canal).
- [ ] **Validación declarativa** — input structs con reglas (required, max_length)
      declaradas en el tipo y errores estructurados automáticos, como reemplazo
      ergonómico de los guards manuales de cada server fn.

## Hardening de seguridad (de las revisiones nativas) → [Issue #2](https://github.com/emimontanari/nexo/issues/2)

Lo que falta de seguridad para el piloto está en [`odd/tasks/piloto.md`](odd/tasks/piloto.md).

- [x] Cookie de sesión con flag `Secure` (tras servir tras HTTPS en el deploy real).
- [x] Equalizar timing del login: verificar contra un hash dummy cuando el email
      no existe (hoy responde más rápido → enumera usuarios).
- [x] Rate-limit en `/api/login` (protección de fuerza bruta).
- [x] Persistir hash del token de sesión (hoy plaintext en `sessions`; un dump de
      DB entrega sesiones vivas).
- [x] Purge de sesiones expiradas (hoy solo se filtran en el lookup, nunca se borran).
- [x] Guard "ya resuelta" en `decide_leave` y `decide_redemption` (re-decidir una
      fila resuelta; los saldos son status-computed así que no corrompe, pero el
      guard corresponde).
- [x] Rechazo explícito (no silent-success) en `save_employee`/`deactivate_employee`
      con id inexistente; seed atómico (transacción); filtro de inactivos en el
      organigrama; bloqueo server-side de reacciones/comentarios por UUID sobre
      posts no visibles (hoy gobierna la UI).
- [x] Test HTTP completo del flujo login/logout (cookies) en el router de tests.

## Comunicación interna (following-ups del módulo) → [Issue #3](https://github.com/emimontanari/nexo/issues/3)

- [ ] Adjuntos: imágenes y videos en posts del muro y noticias.
- [ ] Publicaciones programadas y notificaciones por email/push (requiere scheduler).
- [ ] Encuestas embebidas en posts y métricas de interacción ("interacción medible").
- [ ] Chat 1-a-1 y grupal; live streaming (capa posterior, requiere broadcasting).

## Cultura y People Experience (following-ups del módulo) → [Issue #4](https://github.com/emimontanari/nexo/issues/4)

- [ ] Catálogo de premios gestionable (hoy el canje describe el premio en texto;
      admin debería curar un catálogo con costos en puntos).
- [ ] Saludos automáticos con scheduler (hoy manual, honesto).
- [ ] Programa de referidos, eventos con agenda e inscripción, marketplace interno
      (categorías del catálogo de Humand aún no construidas).

## Próximas capas del catálogo → [Issue #5](https://github.com/emimontanari/nexo/issues/5)

- [ ] **Encuestas y eNPS** — clima y satisfacción, respuestas anónimas, resultados
      segmentados por equipo/área (cierra "de decisiones a ciegas a datos accionables").
- [ ] **Agente IA "Sammy-lite"** — consultas sobre políticas y beneficios. Requiere
      base de conocimiento + LLM externo (API key, costo por consulta).
- [ ] **Formularios genéricos** — motor con tipos de pregunta y lógica; backbone
      que después desbloquea encuestas y mesa de servicios.
- [ ] **Desarrollo de Talento** — aprendizaje, evaluación de desempeño, objetivos,
      plan de carrera.

## Infraestructura → [Issue #6](https://github.com/emimontanari/nexo/issues/6)

- [ ] **Deploy real** — Dockerfile + compose (app + PostgreSQL) en el dokploy de la
      máquina: Nexo deja de ser localhost y pasa a ser una URL mobile-first real.
      Requisito previo del hardening: HTTPS + cookie Secure.
- [ ] **CI** — GitHub Actions corriendo la suite (PostgreSQL service container +
      `cargo test --features ssr`) en cada push.
- [ ] Excluir `target/` de los snapshots de workdir de OpenCode (o podar tras builds
      grandes) — lección del incidente de los 78G.
