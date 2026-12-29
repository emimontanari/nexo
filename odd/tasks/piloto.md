# Piloto

Esfuerzo «Piloto», abierto el 29/12. Objetivo: que una primera empresa real, de menos de 100 personas, use Nexo.

## Specs

S1 a S6 citan, verbatim, el pedido y las decisiones del usuario.

S1 — El pedido (usuario, 28/12, verbatim): «¿Cuánto porcentaje le falta para que una pyme o una empresa entre 100, 50, 30 empleados, menos de 100, ponele, pueda estar operativo con nuestro software? ¿Cuánto nos falta para que una empresa confía cien por ciento en lo que tenemos.»

S2 — Qué se hace (decisión del usuario, 28/12, verbatim): «¿Con qué sigo después?» — «Camino al piloto (recomendado)». Es un despliegue real con HTTPS, lo pendiente de seguridad, dar de alta una empresa importando a su gente, y probar en teléfonos reales.

S3 — Dónde corre (decisión del usuario, 29/12, verbatim): «¿Dónde va a correr Nexo para el piloto?» — «En tu Dokploy, con un dominio tuyo». Falta que el usuario diga el dominio; el despliegue en sí necesita su OK explícito.

S4 — Correos (decisión del usuario, 29/12, verbatim): «Las invitaciones hoy son un enlace que RR.HH. copia y manda a mano. ¿Alcanza para el piloto?» — «No, quiero que Nexo mande los correos». Falta que el usuario elija el proveedor.

S5 — La empresa (decisión del usuario, 29/12, verbatim): «¿Ya tenés la empresa del piloto?» — «Sí, y puedo conseguir su planilla de personal». La importación se construye sobre su archivo real, que el usuario todavía tiene que pasar.

S6 — El repositorio, que es público (decisión del usuario, 29/12, verbatim): «Dejarlo público».

## Tasks

- T1 | S1–S6 | padre + worker | hecho — Este documento, y poner al día «Hardening de seguridad» en `ROADMAP.md`. Risk: ninguno (solo documentos).
- T2 | S2 | worker | en curso — Cabeceras de seguridad en todas las respuestas, y la redirección a `/acceso` de quien no inició sesión, antes de dibujar la página. Risk: item 2 y 3.
- T3 | S2, S5 | worker | pendiente — Una forma de crear la empresa y su primer administrador en una base de producción. Risk: item 1 y 2.
- T4 | S3 | padre + usuario | pendiente (espera el dominio y el OK del usuario) — Despliegue en Dokploy con HTTPS, proxy de confianza, rotación de logs y un control de que el sitio responde. Risk: item 2 y 5.
- T5 | S2 | worker | pendiente — Backups automáticos, cifrados y fuera del servidor, con un simulacro de restauración. Risk: item 1, 2 y 5.
- T6 | S4 | worker | pendiente (espera el proveedor) — Nexo manda los correos: invitaciones y restablecimientos de contraseña. Risk: item 2, 3 y 5.
- T7 | S5 | worker | pendiente (espera el archivo) — Importar a la gente desde la planilla de la empresa del piloto: vista previa, todo o nada, y los managers por correo. Risk: item 1, 2 y 3.
- T8 | S2 | padre + worker | pendiente — Teléfonos reales (iPhone y Android) sobre el sitio desplegado, y los tres defectos de foco y de Escape de `/admin/usuarios` y `/admin/roles` (`odd/tasks/muro-interaccion.md`, L33). Risk: item 6.
- T9 | S2 | worker | pendiente — Control de `Origin` en las funciones de servidor, límite de intentos en los enlaces de acceso, y cambiar la propia contraseña. Risk: item 2 y 3.
- T10 | S2 | worker | pendiente — Los rechazos responden 4xx y no 500. Risk: item 3.
- T11 | S1, S2, S5 | padre + usuario | pendiente — Ensayo general con el archivo real del piloto, y después la salida en vivo. Risk: item 1 y 5.

Ítems de `Risk:` 1 datos, 2 seguridad, 3 contratos, 4 concurrencia, 5 entrega, 6 sin cobertura de tests.

## Log

L1 — Pedido y decisiones del usuario (28 y 29/12, preguntas y opciones elegidas, verbatim):
- Pedido (28/12): «¿Cuánto porcentaje le falta para que una pyme o una empresa entre 100, 50, 30 empleados, menos de 100, ponele, pueda estar operativo con nuestro software? ¿Cuánto nos falta para que una empresa confía cien por ciento en lo que tenemos.»
- «¿Con qué sigo después?» (28/12) — «Camino al piloto (recomendado)».
- «¿Dónde va a correr Nexo para el piloto?» (29/12) — «En tu Dokploy, con un dominio tuyo».
- «Las invitaciones hoy son un enlace que RR.HH. copia y manda a mano. ¿Alcanza para el piloto?» (29/12) — «No, quiero que Nexo mande los correos».
- «¿Ya tenés la empresa del piloto?» (29/12) — «Sí, y puedo conseguir su planilla de personal».
- Sobre el repositorio, que es público (29/12) — «Dejarlo público».

L2 — Relevamiento (29/12), por frente:
- Despliegue. Listo: el control de salud (`/healthz`), la imagen etiquetada con el SHA, el contenedor sin root, los scripts de backup, restauración y vuelta atrás, la configuración validada al arrancar, los proxies de confianza, y las migraciones, solo hacia adelante, al arrancar. Falta: TLS, dominio y proxy; backups fuera del servidor; rotación de logs; monitoreo; y un pipeline de releases.
- Seguridad. Hecho desde que se escribió el ROADMAP: la cookie `Secure`, `HttpOnly` y `SameSite=Lax`, el tiempo parejo y el límite de intentos del login, los tokens de sesión guardados con hash, la limpieza de sesiones vencidas, y los controles que faltaban. Falta: cabeceras de seguridad, control de `Origin`, límite de intentos en los enlaces de acceso, y cambiar la propia contraseña. Sin sesión, `/panel` y `/admin` respondieron 200 cerca del 2% de las veces en una prueba en el navegador. Los rechazos responden 500, que es lo que hace el framework por defecto.
- Alta de la empresa. Falta: no hay forma de crear una empresa ni su primer administrador en una base de producción (los datos de demostración son solo para desarrollo), no hay importación de personas y no se mandan correos. Se puede reusar la importación por CSV de vacaciones.
- Teléfonos. Nunca se probó en Safari, Firefox, teléfonos reales ni con un lector de pantalla. No hay manifest ni íconos.

L3 — T2 como quedó (29/12). Falta su review y probarlo en el navegador; T2 sigue en curso.
- Cabeceras (`src/security_headers.rs`): un solo middleware las pone en todas las respuestas (páginas, redirecciones, 404, funciones de servidor, archivos, descargas y `/healthz`) y no toca las que la respuesta ya trae. Así los enlaces de acceso conservan su `Referrer-Policy: no-referrer`. Los valores:
  - `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY` y `Referrer-Policy: strict-origin-when-cross-origin`.
  - `Permissions-Policy` niega lo que ninguna pantalla usa (cámara, micrófono, ubicación, pagos, USB, sensores, captura de pantalla y leer el portapapeles). Copiar al portapapeles sigue permitido.
  - `Strict-Transport-Security: max-age=31536000`, solo cuando `NEXO_COOKIE_SECURE` vale `true`, que es el valor por defecto en producción; nunca en desarrollo. Sin `includeSubDomains` ni `preload`, porque el dominio todavía no se conoce y puede tener otros sitios sin HTTPS.
- `Content-Security-Policy`: quedó la estricta, con nonce, y no hizo falta ninguna dependencia nueva. Leptos ya genera un nonce por respuesta y lo pone en todos sus scripts; faltaba mandarlo en la cabecera (`protect_page`, desde `shell`).
  - Scripts: los propios y los que llevan el nonce, más `'wasm-unsafe-eval'` para el cliente. No hay `'unsafe-inline'` ni `eval` para scripts.
  - Estilos: solo la hoja propia. Se permiten los atributos `style`, que usan las tablas, el calendario y la vista previa del color.
  - Con `cargo leptos watch` también se permite el WebSocket de la recarga.
- Redirección (`require_page_session` en `src/auth.rs`): sin una sesión viva, toda página de `/panel` y de `/admin` responde 302 a `/acceso` antes de dibujar. Una dirección que no existe sigue dando 404. Los controles de adentro quedan como segunda línea.
  - El 2% del navegador no se reprodujo: la prueba falló antes, en un caso seguro. Un pedido que no nombra `text/html` recibía 200 con `Location`; ahora recibe 302. Con el cambio, 25 vueltas sobre siete páginas dan siempre 302, sin cookie, con una sesión desconocida y con una vencida.
  - Las dos descargas CSV siguen respondiendo 401 sin sesión.
  - Quien inició sesión y no puede entrar a la consola ve lo mismo que antes: 200, con el aviso de permisos dentro del panel.
- Costo: la página usa la sesión que ya buscó el middleware. `/panel` la buscaba 10 veces y ahora la busca una.
- Solo un navegador puede probar que la página se hidrata con esta política, que nada queda bloqueado en la consola, y que las descargas y el botón de copiar andan.
