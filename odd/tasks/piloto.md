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
- T2 | S2 | worker | hecho (commit 76a4583) — Cabeceras de seguridad en todas las respuestas, y la redirección a `/acceso` de quien no inició sesión, antes de dibujar la página. Risk: item 2 y 3.
- T3 | S2, S5 | worker | hecho (commit 760edb3) — Una forma de crear la empresa y su primer administrador en una base de producción. Risk: item 1 y 2.
- T4 | S3 | padre + usuario | pendiente (espera el dominio y el OK del usuario) — Despliegue en Dokploy con HTTPS, proxy de confianza, rotación de logs y un control de que el sitio responde. Risk: item 2 y 5.
- T5 | S2 | worker | hecho (commits 043c509, afdd661, b784aa2) — Backups automáticos, cifrados y fuera del servidor, con un simulacro de restauración. Risk: item 1, 2 y 5.
- T6 | S4 | worker | pendiente (espera el proveedor) — Nexo manda los correos: invitaciones y restablecimientos de contraseña. Risk: item 2, 3 y 5.
- T7 | S5 | worker | pendiente (espera el archivo) — Importar a la gente desde la planilla de la empresa del piloto: vista previa, todo o nada, y los managers por correo. Risk: item 1, 2 y 3.
- T8 | S2 | padre + worker | en curso (los defectos: hecho (commits be5b209, 92fb1d8, 2b84e8e), probado en el navegador; los teléfonos reales esperan el sitio desplegado) — Teléfonos reales (iPhone y Android) sobre el sitio desplegado, y los tres defectos de foco y de Escape de `/admin/usuarios` y `/admin/roles` (`odd/tasks/muro-interaccion.md`, L33). Risk: item 6.
- T9 | S2 | worker | hecho (commits 81d78c3, 88f7dd8) — Control de `Origin` en las funciones de servidor, límite de intentos en los enlaces de acceso, y cambiar la propia contraseña. Risk: item 2 y 3.
- T10 | S2 | worker | hecho (commit 0b775a6), probado en el navegador — Los rechazos responden 4xx y no 500. Risk: item 3.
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

L4 — T3 como quedó (29/12), y lo que pidió el review de T2. Falta el review de esto; T3 sigue en curso, y T2 también, hasta que termine su prueba en el navegador.
- Review de T2 (`76a4583`, `review-812fa7ee6fb9542b`, aprobado, 3 lentes). Se hicieron las dos cosas que marcó:
  - Si la búsqueda de la sesión falla (base caída, pool agotado), la página ya no redirige a `/acceso`: deja el error en el log y responde 503 con «No pudimos atender el pedido. Probá de nuevo en un momento.». Sin sesión sigue siendo 302.
  - Un test revisa que ninguna página del panel ni de la consola, ni la portada, `/acceso` o el 404, traiga manejadores en línea (`on…=`), que la política bloquearía. No había ninguno.
- El comando (`src/setup.rs`): `nexo setup --company … --admin-first-name … --admin-last-name … --admin-email … [--time-zone …]`. Está explicado en el README, «Puesta en marcha de una empresa».
- Decisiones:
  - No inserta una empresa: le cambia el nombre y la zona a la fila que crea la migración 0010. El esquema admite varias empresas, pero hoy una instalación es de una sola, y esa fila ya trae los catálogos. Conserva su `slug`, `nexo-demo`, que ninguna pantalla lee.
  - Solo corre si no hay ninguna persona ni ningún usuario en toda la base. Con dos corridas a la vez, una gana y la otra se niega.
  - Nombre y apellido van en dos opciones, como en el legajo: partir un nombre completo sería adivinar.
  - La persona se crea con las mismas funciones que una invitación de la app (legajo, usuario, enlace) y recibe el rol Administrador. No queda una entrada en el historial de roles, porque nadie de la empresa lo asignó.
  - Empresa, persona, usuario, rol y enlace van en una sola transacción. Las migraciones pendientes se aplican antes, como cuando arranca el servidor, y no se deshacen si después se niega.
  - `--reissue` hace falta: el enlace dura 7 días y, sin otro administrador, nadie podría dar uno nuevo. Solo sirve mientras la persona no ingresó.
  - `NEXO_PUBLIC_URL` es nueva y opcional, también en `docker-compose.prod.yml`. Con ella el comando imprime el enlace completo; sin ella, la ruta.
  - Al elegir la contraseña, la persona entra a `/panel`, como con cualquier invitación, y de ahí pasa a `/admin`.
- El primer día la empresa ya tiene: ocho tipos de licencia activos, los feriados nacionales de 2026 y 2027, los permisos por defecto de Líder y Colaborador, cuatro turnos (Mañana, Tarde, Noche y Descanso) y cuatro valores para los reconocimientos (Excelencia, Trabajo en equipo, Innovación y Cercanía).
- Le falta, y se carga desde la app: áreas, puestos, sedes, segmentos, patrones de turno, el email de soporte y el color de la marca.
- Huecos, sin pantalla ni comando:
  - Los valores de los reconocimientos no se pueden cambiar: quedan los cuatro de la migración 0009.
  - Si la única persona con el rol Administrador ya ingresó y pierde su contraseña, nadie puede restablecerla. Por eso el README recomienda que haya al menos dos.

L5 — T2 probada en el navegador, T3 cerrada, y los defectos viejos que aparecieron (29/12). T2 y T3 quedan hechas.
- T2 en el navegador (Chrome sin ventana, a 1440x900 y 390x844, sobre `76a4583`):
  - Ninguna violación de la política en 122 páginas cargadas: 41 direcciones como administrador y 17 como colaborador, a los dos tamaños, más las públicas. Se probó que la escucha funciona inyectando contenido prohibido.
  - Sin sesión, 14.400 pedidos dieron todos `302 /acceso`.
  - Con la política puesta andan las descargas (salvo los dos reportes de abajo, por otra causa), los botones de copiar, los estilos en línea y los formularios enviados antes de hidratar. El sitio no se deja mostrar en un marco. Las cabeceras son las de L3.
- T3 (`760edb3`) quedó como dice L4: `nexo setup` le pone nombre a la empresa y da el enlace de su primer administrador.
- La prueba encontró cuatro defectos anteriores a T2: los dos «Generar» de los reportes no descargaban, una barra al final de la dirección mandaba a `/acceso`, las contraseñas distintas sin JavaScript llevaban a la portada, y la hoja de marcaje se desbordaba en el teléfono.
- T8, su parte de defectos: esos cuatro, los tres de foco y Escape de L33 de `odd/tasks/muro-interaccion.md`, y el aviso de permisos. Faltan su review y probarlos en el navegador.
  - Reportes: los dos «Generar» llevan `download`, como el CSV de usuarios. Sin eso, el router del cliente los tomaba por una página. No hay otro enlace de descarga con el mismo problema.
  - Barra final: la dirección de una página con una barra de más responde 302 a la misma sin ella, con su consulta, haya sesión o no. Son rutas propias, una por página: la portada, `/api`, los archivos y lo que no existe quedan como estaban.
  - Invitación y restablecimiento sin JavaScript: todo rechazo vuelve a la misma página con su mensaje, y el enlace sigue sirviendo. Esas páginas no mandan `Referer`, que es a donde vuelve el framework.
  - Hoja de marcaje: la ensanchaba el texto oculto del encabezado de su tabla, que se salía del contenedor con scroll. Las tablas de Control horario y de Aprobaciones tenían lo mismo y se corrigieron igual.
  - Alta de usuario: la misma tecla Escape que abría la pregunta la cerraba. Un diálogo ya no toma una tecla que otro usó.
  - Perfil de usuario: Escape lo cierra. Con cambios sin guardar pregunta primero, y ahora también «Volver a Usuarios», que antes los perdía sin avisar.
  - Foco: el alta y el perfil lo toman en su título al abrirse. Al cerrarse, ellos y el detalle de un rol lo devuelven a lo que los abrió o, si ya no está, a la fila o al botón que corresponde.
  - Permisos: quien entra a una página de la consola sin poder lee solo «No tenés permisos para esta acción.», sin el texto del error alrededor.

L6 — Review de T3, los defectos de T8 cerrados, y T9 como quedó (29/12). T9 sigue en curso: faltan su review y probarla en el navegador.
- Review de T3 (`760edb3`, `review-5656b0400f6d5df3`, aprobado, 3 lentes), dos observaciones:
  - No había un test de que `--reissue` se niega con un administrador desactivado. Ahora lo hay: se niega y no escribe nada, lo haya desactivado la app o solo esté inactivo su legajo. No hizo falta cambiar el comando.
  - Un `NEXO_PUBLIC_URL` mal escrito impide arrancar todo el servidor, aunque solo lo usaba `nexo setup`. Queda así a propósito, porque los correos de T6 lo van a necesitar bien; se revisa ahí. Desde T9 también lo usa el control de origen.
- T8, su parte de defectos (`be5b209`): quedó como dice L5.
- Control de origen (`src/origin.rs`): todo pedido que no sea de solo lectura, en cualquier ruta, tiene que venir del propio sitio. Si no, 403 con una frase en español, antes de que corra nada. Hasta ahora solo protegía el `SameSite=Lax` de la cookie, que sigue.
  - Con `Origin`, tienen que coincidir el esquema, el host y el puerto con los de `NEXO_PUBLIC_URL`, si está puesta. Si no, con el `Host` del pedido, o con `X-Forwarded-Host` y `X-Forwarded-Proto` cuando los manda un proxy de confianza. Sin proxy declarado, el sitio es HTTPS si la cookie es `Secure`, y HTTP si no.
  - Sin `Origin`, decide `Sec-Fetch-Site`: pasan `same-origin` y `none`. `Origin: null` cuenta como si no estuviera, porque es lo que mandan los formularios de invitación y restablecimiento antes de hidratar (su página es `no-referrer`).
  - Sin ninguna de las dos cabeceras, pasa: no es un navegador, o es uno viejo, y ahí queda solo `SameSite`. Es el costo de no dejar afuera a nadie. La excepción es `null` sin `Sec-Fetch-Site`, que se rechaza: en un Safari anterior al 16.4, un enlace de acceso enviado antes de hidratar da 403, y al reintentar ya hidratado anda.
  - Para el despliegue (T4): si el proxy no se declara en `NEXO_TRUSTED_PROXIES` y cambia el `Host`, nadie puede ingresar. Con `NEXO_PUBLIC_URL` puesta eso no pasa, pero entonces solo sirve esa dirección. En desarrollo no cambia nada: la recarga usa otro puerto, pero no manda pedidos.
- Límite de los enlaces de acceso (`limit_links` en `src/auth/access.rs`): 300 pedidos cada 15 minutos por dirección, contados aparte de los ingresos y con la misma maquinaria. Cuentan las dos páginas y las dos funciones de servidor que usan.
  - Son 300 y no 20 porque elegir la contraseña lleva dos pedidos, y el día del alta una empresa de 100 personas entra desde una sola dirección. El token tiene 256 bits: el límite no lo protege de que lo adivinen, acota el trabajo que puede pedir una dirección.
  - Pasado el límite: 429 en español con `Retry-After`, sin leer el token, así que la respuesta es la misma con un enlace vivo o uno inventado, y el vivo sigue sirviendo.
- Cambiar la propia contraseña (`src/auth/password.rs`): una tarjeta en «Mi legajo», también para quien no tiene legajo, con la actual y la nueva dos veces. Anda con JavaScript y sin él.
  - La nueva sigue la regla de siempre (8 caracteres) y no puede ser la actual.
  - La actual se verifica como un intento de ingreso: mismo costo, misma demora por email y mismo límite por dirección. Una sesión abierta no sirve para adivinarla.
  - En una sola transacción cambia la contraseña y cierra las otras sesiones de la persona; la que usó queda. Todo rechazo no escribe nada. Si mientras tanto un restablecimiento o una baja cerró esa sesión, gana lo otro.
  - Una cuenta que nunca eligió contraseña no puede tener una sesión. Si la tuviera, leería «La contraseña actual no es correcta.», porque la suya no la conoce nadie.
  - Un enlace de restablecimiento pendiente sigue sirviendo hasta que vence: no se pidió anularlo.

L7 — T5 como quedó (29/12): backups cifrados fuera del servidor. T5 queda hecha. Cómo se usa está en el README, «Copias fuera del servidor».
- Qué se hizo:
  - Un servicio `offsite` en `docker-compose.prod.yml` cifra cada backup local, periódico o manual, con `age` y lo sube con `rclone` a un bucket compatible con S3. Mira cada 5 minutos; lo que falla se reintenta en la pasada siguiente.
  - `scripts/backup.sh` suma `--offsite-list`, `--offsite-sync` y `--offsite-fetch`, que deja un dump validado para `scripts/restore.sh`, que no cambió.
  - `scripts/drill-offsite.sh` es el simulacro completo, en contenedores descartables. En CI corre en un job aparte, `backups`.
- Decisiones:
  - Apagado por defecto: se prende con `COMPOSE_PROFILES=offsite`. Si se cargan las `NEXO_OFFSITE_*` y se olvida el perfil, no se copia nada ni avisa.
  - Va en otro contenedor, para que una subida trabada no frene el backup local. No tiene la contraseña de la base, y el de backups no tiene las credenciales del bucket.
  - En el servidor está solo la clave pública de `age`: quien entre ahí no puede descifrar las copias.
  - Cada subida va con un nombre provisorio, se verifica (tamaño y checksum) y recién entonces toma el definitivo, que nunca se reemplaza. El servicio y `--offsite-sync` comparten un lock.
  - No hay archivo de estado: lo que ya se subió se sabe listando el bucket.
  - Retención: 7 diarias, 4 semanales y 7 manuales. Solo se poda si no quedó nada sin subir, y nunca la más nueva de cada tipo.
  - El servicio queda `unhealthy` si pasan 30 minutos sin una pasada buena ni una copia verificada.
  - Descifrar no prueba el origen de una copia. El README lo explica y recomienda versionado o bloqueo de objetos, no una clave de solo escritura: el servicio tiene que leer para verificar y borrar para podar.
- Resultado: el simulacro destruyó el stack y sus volúmenes y restauró desde el bucket 54 tablas y 2142 filas, idénticas. Pasan los 14 controles del simulacro y los 130 de los scripts.
- Reviews, los tres aprobados:
  - `043c509`, `review-4451d93314f6ed26`, 3 lentes: seis observaciones, corregidas en `afdd661`. Dos pasadas a la vez podían borrar una copia buena, una copia sin verificar podía pasar por buena, una poda que fallaba no se reintentaba, no se notaba si las copias dejaban de salir, una clave pública mal copiada pasaba, y faltaba explicar que descifrar no prueba el origen.
  - `afdd661`, `review-31849b690eb69206`, 2 lentes: dos observaciones, corregidas en `b784aa2`. Una pasada larga que avanzaba se veía `unhealthy`, y los `.part` viejos podían llenar el bucket y trabar todo.
  - `b784aa2`, `review-e94f7d79a3d609aa`, 1 lente: ninguna.
- Qué tiene que dar el usuario:
  - Un bucket privado en un proveedor compatible con S3, y una clave de acceso solo para ese bucket (listar, leer, escribir y borrar).
  - Un par de claves de `age`, creado en su propia computadora. Al servidor va solo la pública. Si pierde la privada, pierde las copias.
- Nunca se probó: un proveedor real, Dokploy, ni el job `backups` en GitHub Actions. El simulacro restaura con un contenedor de relleno, no con la app real.
- Queda:
  - Avisar a alguien cuando las copias dejan de salir: hoy se ve en `docker compose ps` y en el log, pero hay que mirar.
  - Con el bucket real, bajar y descifrar una copia con la clave privada verdadera antes de cargar datos del piloto.

L8 — Review de T9 y cierre de lo que quedó suelto (29/12). Faltan el review de esto y probar T9 en el navegador.
- Review de T9 (`81d78c3`, `review-5e883d15522588d3`, aprobado, 3 lentes), cinco observaciones que no bloqueaban. Las cinco están hechas:
  - Un enlace de restablecimiento pendiente sobrevivía al cambio de la propia contraseña, y quien lo tuviera podía poner otra. Ahora el cambio borra los enlaces de la persona, en la misma transacción. Reemplaza lo que decía L6.
  - Un doble clic mandaba el cambio dos veces, y el segundo se leía como contraseña actual incorrecta. El botón se deshabilita mientras espera la respuesta. En el servidor, el mismo cambio que llega mientras el primero está en curso responde bien y no escribe nada. Si llega cuando el primero ya terminó, sigue siendo una contraseña actual incorrecta: responder otra cosa le confirmaría la nueva a quien la adivina con una sesión abierta. Eso solo puede pasar sin JavaScript.
  - De dos cambios distintos a la vez, desde la misma sesión, quedaba el segundo sin avisar. Ahora gana el primero: con el lock tomado se controla que la contraseña guardada siga siendo la que se verificó, y si no, se rechaza sin escribir.
  - Un origen rechazado no dejaba nada en el log. Ahora deja una línea por minuto como mucho, con el origen (o el `Sec-Fetch-Site`) que llegó y el que se esperaba, recortados, y nada más del pedido. Usa el mismo log acotado de los 429.
  - Sin JavaScript, el aviso de que la contraseña cambió dependía de un parámetro de la dirección, que cualquier enlace podía llevar. Ahora depende de una cookie que deja el cambio (`HttpOnly`, `SameSite=Lax`, solo para «Mi legajo», un minuto) y que la página borra al mostrarlo.
- Rechazos: `/acceso`, «Mi legajo», Reconocimientos, Canjes y Celebraciones muestran solo la frase, sin «error running server function» adelante.
- `NEXO_PUBLIC_URL` se guarda en un solo lugar de la configuración (`HttpSettings`); lo leen `nexo setup` y el control de origen.
- El README y `docker-compose.prod.yml` dicen que el control de origen usa `NEXO_PUBLIC_URL` y las cabeceras de los proxies de confianza, y avisan que hay que configurarlos antes de salir en vivo.
- La nota de los backups pasó a L7.

L9 — Review de lo que cerró L8 (29/12): `88f7dd8`, `review-d0a1cb5822c2b0c6`, aprobado, 2 lentes, sin observaciones. Su prueba en el navegador está en curso.

L10 — T10 como quedó (29/12): los rechazos responden 4xx. T10 sigue en curso: faltan su review y probarla en el navegador.
- Cómo (`src/refusals.rs`): un solo middleware alrededor de las páginas y las funciones de servidor. Cuando una función responde el 500 del framework, lee la frase y decide el estado. No cambia el cuerpo, ningún mensaje, ni qué se rechaza. No toca los estados puestos a propósito (el 429 del ingreso) ni la redirección de un formulario enviado sin JavaScript.
- Qué es un rechazo lo sigue diciendo `is_refusal`: una frase para la persona, que empieza con mayúscula. El estado sale de la frase:
  - 401: «Necesitás iniciar sesión.» y «Credenciales inválidas.».
  - 403: «No tenés permisos para esta acción.».
  - 404: «No encontramos…», y lo que «no existe» (o «ya no existe»). Esto último, con dos puntos en la frase, no: es la corrección de un campo.
  - 422: todo lo demás.
  - 500: las fallas. También «No pudimos completar la acción…», que se lee como un rechazo pero tapa una falla.
- Qué no se distingue, porque cada función tendría que decir de qué tipo es su rechazo:
  - Un conflicto o algo ya resuelto responde 422, no 409. También lo que no se puede por ser uno mismo («No podés resolver tu propia solicitud.») y una cuenta desactivada que ingresa con su contraseña.
  - Lo elegido en un formulario que ya no existe («El puesto seleccionado no existe.») responde 404, no 422.
  - Un pedido con los datos mal formados, que el framework rechaza antes de que corra la función, sigue en 500: no es una frase nuestra. La app no manda pedidos así.
  - Dos frases que tapan un dato roto en la base («Política guardada inválida…» y «Saldo no disponible.») responden 422, como cualquier frase. Las restricciones de la base no dejan llegar a la primera.
  - Un mensaje nuevo de permisos o de sesión con otras palabras respondería 422: hay que usar las constantes.
- Tests: cambió solo el estado esperado en 188 comprobaciones de 60 archivos: 23 a 401, 40 a 403, 22 a 404, 71 a 422, y 32 que esperan el de la frase que comprueban, porque prueban rechazos de varios tipos. Cinco siguen en 500: cuatro fallas de la base y un pedido mal formado.
- Solo un navegador puede probar que la app ya hidratada muestra cada rechazo como antes. El cliente del framework lee igual cualquier estado de 400 a 599.

L11 — Prueba en el navegador de `88f7dd8`, review de T10, y lo que se corrigió (29/12). T9 y T10 quedan hechas; T10 es posterior a esa prueba, así que falta verla en el navegador. De lo corregido acá faltan el review y volver a probarlo en el navegador.
- La prueba (Chrome sin ventana, a 1440x900 y 390x844). Anduvo, a los dos tamaños:
  - Control de origen, con formularios reales antes y después de hidratar. La app y los formularios mandan `Origin: http://localhost:3090` y `Sec-Fetch-Site: same-origin`; los de invitación y restablecimiento, antes de hidratar, `Origin: null` y `same-origin`. Lo que viene de otro sitio recibe 403.
  - Límite de los enlaces de acceso: 429 con `Retry-After` al llegar a 300, y un enlace vivo vuelve a servir cuando pasa la ventana.
  - Cambiar la propia contraseña, en todos los casos.
  - Los defectos de antes: las descargas de los reportes, la barra final (con 23 formas de querer salir del sitio), los formularios de acceso sin JavaScript, las tres páginas de Control horario sin desborde a 390, y los rechazos como frases.
  - La pregunta del alta, el foco y Tab en las capas, y `/admin/roles`. Ninguna violación de la política de contenido.
- Falló una cosa, que bloqueaba: el primer cambio en una tarjeta del perfil de usuario no contaba como cambio sin guardar, y al salir se perdía sin preguntar. Aparte marcó otras cuatro. Las cinco están corregidas:
  - La causa: el efecto que olvida los cambios al pasar a otra tarjeta seguía a un memo que nadie había leído. El primer cambio lo leía, eso despertaba al efecto, y el efecto borraba la marca recién puesta. Ahora el efecto lee el memo. Volver un campo a como estaba sigue contando como cambio.
  - Perfil: preguntan también las secciones, cualquier otro enlace de adentro, abrir otra tarjeta y reactivar a la persona. «Descartar cambios» sigue a donde se iba; en la reactivación solo cierra la tarjeta, y hay que volver a confirmarla. «Cancelar» y el Atrás del navegador siguen sin preguntar.
  - Alta de usuario: Escape anda aunque nada tenga el foco, y también mientras carga. Al cambiar de paso, el foco va al título del paso nuevo.
  - Si la fila de la persona no está en la página de la lista, al cerrar el perfil el foco va al título de la página. Vale para toda vista que devuelve el foco así.
  - Al salir de la sesión, la barra pedía el reloj y la cuenta de avisos porque cambiaba la dirección. Ahora no lee nada de nuevo fuera de `/panel` y `/admin`. Sin sesión esos pedidos responden 401, y la barra los toma sin mostrar un error.
- Review de T10 (`0b775a6`, `review-07c11688bd7f17c5`, aprobado, 2 lentes), dos sugerencias:
  - Los dos puntos se miraban solo en «… no existe», y L10 decía que en las dos formas. Está bien el código: en «No encontramos esa área: puede que la hayan eliminado.» lo que sigue explica qué falta, no corrige un campo. Hoy esa frase la escribe la pantalla de Ajustes; ningún rechazo del servidor junta las dos cosas. Se corrigió L10 y hay un caso en el test.
  - Que los tests calculen el estado esperado con `status_of` queda así: esas comprobaciones prueban rechazos de varios tipos por la frase, y qué estado le toca a cada frase lo fijan, con el número escrito, los tests de `src/refusals.rs` y de `refusal_status_http.rs`.
- Queda: desactivar a la persona desde el menú, con una tarjeta a medio editar, vuelve a leer el perfil y pierde esos cambios sin preguntar.
- Solo un navegador puede probar que los eventos llegan (Escape, los enlaces, el foco) y que la consola queda limpia al salir de la sesión. Para el perfil hay un test de Playwright, `end2end/tests/profile-unsaved.spec.ts`, que no se corrió.

L12 — Una regresión de L11, encontrada en el navegador (29/12): en el alta de usuario, con datos cargados, Escape cerraba y los perdía sin preguntar. Está corregida; faltan su review y volver a probarla en el navegador.
- La prueba de `92fb1d8` (Chrome sin ventana, a 1440x900 y 390x844): los 12 controles del perfil de usuario (control A) pasaron a los dos tamaños. El resto de la prueba seguía en curso al escribir esto.
- El defecto: pasaba al abrir el alta por su dirección o desde el menú. «Cancelar» sí preguntaba. Antes de `92fb1d8`, Escape también.
- La causa: el encabezado del alta registraba su propia escucha de Escape en la ventana, y se dibuja dos veces, mientras carga y con los pasos. `Suspense` crea lo que muestra mientras carga aunque los datos ya estén, y lo conserva vivo y oculto hasta que él mismo se va. Así quedaban dos escuchas, y la primera, la de la carga, cerraba sin preguntar. La baja de la escucha (`on_cleanup`) estaba bien puesta, pero no corría mientras el alta seguía abierta.
- La regla, en `escape_closes` (`src/ui/drawer.rs`):
  - Una sola escucha por capa. La registra el componente que dibuja la capa, nunca lo que va adentro de un `Suspense`.
  - El contenido que llega después y cierra de otra manera no escucha: toma la respuesta (`EscapeLayer::answers`). Contesta solo el último que la tomó, y la deja al irse.
  - Una tecla cierra una sola capa. La de abajo no contesta si tiene otra ventana modal encima, ni si algo ya usó la tecla (`preventDefault`): un menú, una búsqueda, o un diálogo que ya se cerró cuando la tecla llega a la ventana.
- Alta: mientras carga, o si la carga falla, Escape cierra. Con los pasos en pantalla, pregunta si hay algo cargado.
- Perfil: no tenía el problema. Registra una sola escucha, en la página y fuera de lo que carga, y es la misma antes y después de cargar.
- Solo un navegador puede probar que la tecla llega a la ventana, que hay una sola escucha puesta, y el orden real entre la capa y un diálogo o un menú abierto encima.

L13 — Reviews y pruebas en el navegador de `92fb1d8` y `2b84e8e` (29/12). La parte de defectos de T8 y T10 quedan hechas y probadas en el navegador. De T8 faltan los teléfonos reales, que esperan el sitio desplegado.
- Reviews, los dos aprobados, 2 lentes cada uno:
  - `92fb1d8`, `review-9834187170317218`: una sugerencia, que no hay un test de la pregunta al reactivar. La cubrió la prueba en el navegador.
  - `2b84e8e`, `review-e46e931975325892`: sin observaciones.
- Tests: la suite completa sobre `2b84e8e`, corrida por el padre, dio 2173 + 8 + 6 pasados, 0 fallados y 1 ignorado. Los de los scripts de backup, 130 de 130 sobre `92fb1d8`.
- Prueba de `92fb1d8` (imagen `nexo:piloto3`, Chrome sin ventana, a 1440x900 y 390x844). Anduvo:
  - Perfil: los 12 controles preguntan después de UN cambio, con Escape y con «Volver». Preguntan también las secciones, otra tarjeta, el enlace de adentro de una tarjeta y «Reactivar».
  - Foco: vuelve a la fila, al título (`<h1>`) de la página o al enlace del rol.
  - Salir de la sesión deja la consola limpia (8 veces por tamaño), y la campana y el reloj se siguen actualizando al navegar.
  - T10, con la app hidratada: cada rechazo muestra la misma frase en español que antes. Ninguna violación de la política de contenido. Los estados:
    - 401: contraseña incorrecta, y sesión cerrada desde otro lado (la página queda y el texto sin publicar se conserva).
    - 403: sin permisos, y lo que viene de otro sitio.
    - 404: actuar sobre una publicación o un comentario borrado.
    - 422: email duplicado, nombre de segmentación repetido, licencia superpuesta, marcar dos veces y contraseña corta.
    - 429: el límite de intentos del ingreso.
    - 302: una página sin sesión.
  - Falló una cosa: Escape en el alta cerraba sin preguntar. Es la regresión de L12.
- Segunda prueba, de `2b84e8e` (imagen `nexo:piloto4`). Anduvo todo:
  - Alta: pregunta con una sola letra escrita, abierta por su dirección y desde el menú, con el foco en el campo o en nada, en los cuatro pasos y 5 segundos después de cargar. Un segundo Escape cierra solo la pregunta, con los datos intactos. Mientras carga, Escape cierra.
  - Con «Crear usuario» en curso, 0, 1, 2 o 5 Escapes dan un solo pedido y un solo usuario.
  - Al abrirla cinco veces seguidas, las escuchas de `keydown` de la ventana van de 5 a 7 y vuelven a 5. En el perfil, de 5 a 9 y vuelven a 5.
  - El perfil, `/admin/roles`, `/admin/segmentacion` (con un diálogo sobre otro) y los diálogos del Muro cierran una capa por tecla. Lo que ya andaba sigue andando.
- Queda, sin corregir:
  - En el perfil, con el menú de acciones abierto y el foco perdido en la página, un solo Escape cierra el menú y el perfil. Con cambios sin guardar aparece la pregunta y no se pierde nada. En el Muro, el menú de una publicación y el selector de reacciones ignoran Escape cuando nada tiene el foco.
  - «Salir sin crear» con una creación en curso dice «El usuario no se crea.», pero el usuario se crea.
  - Si las opciones del alta no cargan, se lee el texto crudo «error reaching server to call server function: TypeError: Failed to fetch».
  - Una dirección escrita a mano con `perfil=` y `alta=usuario` abre las dos capas, y un solo Escape cierra las dos.
  - Aprobar una licencia que otra pestaña ya resolvió muestra «La solicitud ya fue resuelta.» con estado 200, porque `bulk_decide_leaves` informa los rechazos adentro de su respuesta.
  - En el perfil, «Cancelar» y el Atrás del navegador no preguntan, y tampoco desactivar desde el menú con una tarjeta a medio editar.
  - «Política guardada inválida…» y «Saldo no disponible.» responden 422, aunque avisan de un dato roto en la base.
- No se probó: Safari, Firefox, teléfonos reales, ni el indicador de carga a 390. Las listas y los selectores de fecha nativos se manejaron por script, salvo uno por tamaño con teclas reales. Los dos tests de Playwright, `end2end/tests/profile-unsaved.spec.ts` y `end2end/tests/wizard-escape.spec.ts`, están escritos y nunca se corrieron.
