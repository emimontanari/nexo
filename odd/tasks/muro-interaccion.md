# Muro — interacción

Módulo "Muro — interacción" (issues #72 a #78), abierto el 27/12. Misma regla que los módulos anteriores: replicar la referencia pantalla por pantalla con identidad Nexo, diseño primero y con OK del usuario.

## Specs

S1 a S7 citan, verbatim, la línea "Alcance" de cada issue (`research/humand/README.md`, líneas 396–402).

S1 — Tarjeta de publicación (issue #72, F1-31): "Menú editar/eliminar, "ver más" y contadores de reacciones y comentarios".

S2 — Publicaciones fijadas en el muro (issue #73, F1-32): "Fijar desde el menú; bloque de fijadas con contador".

S3 — Respuestas a comentarios (issue #74, F1-33): "Un nivel de respuestas con "responder" y "mostrar más"".

S4 — Confirmación de lectura (issue #75, F1-34): "Registrar vistas y mostrar "visto por N"".

S5 — Reacciones con emoji (issue #76, F1-35): "Set acotado de reacciones y selector".

S6 — Encuestas en publicaciones (issue #77, F1-36): "Publicación con opciones de voto y resultados".

S7 — Publicación programada (issue #78, F1-37): "Fecha y hora futura de publicación".

S8 — Quién modera (decisión del usuario, 27/12, pregunta y opción elegida, verbatim): «¿Quién puede eliminar publicaciones ajenas y fijar publicaciones en el Muro?» — «Permiso nuevo «Moderar el muro» (recomendado)». El autor edita y elimina lo suyo; quien tiene el permiso elimina lo de otros y fija; de entrada solo lo tiene Administrador.

S9 — Quién ve las lecturas (decisión del usuario, 27/12, verbatim): «¿Quién ve el «Visto por N» y la lista de quiénes lo vieron?» — «Número: todos; nombres: autor y moderadores (recomendado)».

S10 — Reacciones (decisión del usuario, 27/12, verbatim): «¿Qué reacciones ofrecemos?» — «Seis fijas con emoji, una por persona (recomendado)». Son 👍 ❤️ 👏 🎉 😂 😮; los «me gusta» que ya existen pasan a ser 👍.

S11 — Qué más entra (decisión del usuario, 27/12, verbatim): «¿Qué entra en este módulo además de los siete issues?» — «Lo mismo en Noticias», «Paginado del feed («Cargar más»)» y «Editar y eliminar comentarios». Las notificaciones no fueron elegidas: quedan fuera de alcance.

S12 — Valores por defecto del padre (aprobados por el usuario el 27/12, junto con el diseño: L5):
- Editar: una publicación o un comentario editado muestra «editada» o «editado». La audiencia no se puede cambiar después de publicar.
- Eliminar: la publicación desaparece con sus comentarios y reacciones, y se limpia su audiencia.
- Fijar: sin límite de fijadas, ordenadas por el orden en que se fijaron (con una secuencia, nunca comparando la hora del reloj).
- Vistas: una vista cuenta cuando la publicación estuvo en pantalla, una sola vez por persona; el autor no cuenta.
- Encuestas: una sola opción por persona, de 2 a 6 opciones y fecha de cierre opcional. El voto se puede cambiar hasta el cierre. Los resultados se ven después de votar o después del cierre, y son solo cantidades: nadie ve nombres. Con votos, la pregunta y las opciones no se pueden editar.
- Programar: quien puede publicar puede programar, en la zona horaria de la empresa. Las pendientes están en una vista «Programadas» de su autor, donde se editan o se cancelan; nadie más las ve hasta su hora (se filtra al leer, sin tareas en segundo plano).
- Programar, si el autor ya no puede (decisión del usuario, 28/12, verbatim): «Una publicación programada cuyo autor fue desactivado o perdió el permiso de publicar antes de la hora: ¿qué hacemos?» — «No sale (recomendado)». A su hora no se publica: queda en las «Programadas» de su autor, marcada como no publicada, y la puede cancelar si vuelve a tener acceso.
- Reconocimientos: la publicación automática de un reconocimiento la eliminan solo los moderadores (no quien lo dio), y no se edita.
- Noticias: tiene el menú, fijar, la edición de comentarios y «Visto por», y no tiene encuestas ni programación. «Moderar el muro» también vale para las noticias.
- Fuera de alcance: «Copiar enlace», «Silenciar» y «Reportar». No se dibujan ni se agregan controles muertos.

## Tasks

- T1 | S1–S12 | padre + worker | hecho (commit ca2c026) — Documento del módulo y diseño, con OK del usuario. Risk: ninguno (solo documentos).
- T2 | S1, S8, S11, S12 | worker | hecho (commits 34fd7e7, afc6387) — Permiso «Moderar el muro» y eliminar una publicación desde el menú, con limpieza de su audiencia, en Muro y Noticias (#72). Risk: item 1, 2 y 3.
- T3 | S1 | worker | hecho (commit 3092eb4) — Editar una publicación, en Muro y Noticias (#72). Risk: item 1 y 2.
- T4 | S11 | worker | hecho (commit 4940452) — Editar y eliminar comentarios, en Muro y Noticias. Risk: item 1 y 2.
- T5 | S2, S8 | worker | hecho (commit 3315d72) — Fijar y desfijar desde el menú, en Muro y Noticias (#73). Risk: item 1, 2 y 4.
- T6 | S11 | worker | hecho (commit f65d679) — Paginado del feed con «Cargar más», en Muro y Noticias. Risk: item 3.
- T6b | S11 | worker | hecho (commit d2f333e) — Una sola tarjeta para Muro y Noticias, y un cambio guardado que se ve aunque el feed no se pueda volver a leer. Risk: ninguno (solo pantalla).
- T7 | S5, S10, S11 | worker | hecho (commit 8257f17) — Las seis reacciones y su selector, con migración de los «me gusta», en Muro y Noticias (#76). Risk: item 1, 3 y 4.
- T8 | S3, S11 | worker | hecho (commit 0ddf6af) — Un nivel de respuestas con «Responder» y «Mostrar más», en Muro y Noticias (#74). Risk: item 1 y 3.
- T9 | S4, S9 | worker | hecho (commits a13452e, 788b4e3) — Registrar vistas, «Visto por N» y la lista de quiénes la vieron, en Muro y Noticias (#75). Risk: item 1, 2 y 4.
- T10 | S6 | worker | hecho (commit 04110e0) — Encuestas: crear y votar (#77). Risk: item 1, 3 y 4.
- T11 | S6 | worker | hecho (commit 04dfdae) — Resultados y cierre de una encuesta (#77). Risk: item 2.
- T12 | S7, S12 | worker | hecho (commits 5e178a1, 02512b7, b234947, 7d0511f) — Programar una publicación y la vista «Programadas» (#78). Risk: item 1, 2 y 3.

Ítems de `Risk:` 1 datos, 2 seguridad, 3 contratos, 4 concurrencia, 5 entrega, 6 sin cobertura de tests.

## Log

L1 — Pedido del usuario (27/12, verbatim): el padre propuso «Yo seguiría con Muro, que ya tiene el selector de audiencia y le falta editar y borrar publicaciones» y el usuario respondió «si sigamos».

L2 — Relevamiento de solo lectura (27/12), estado de cada issue hoy:
- #72, en parte: «Ver más» y los contadores de reacciones y comentarios existen; no hay menú, ni editar, ni eliminar.
- #73, en parte: el bloque «Publicaciones fijadas» con contador existe, pero solo una noticia se puede fijar, y solo al crearla.
- #74 a #78, faltan. La reacción de hoy es una sola («me gusta»), una por persona y por publicación (`post_reactions`).
- Hay dos componentes `PostCard`: el del Muro en `src/muro/feed.rs` y el de Noticias en `src/comms.rs`.
- Eliminar una publicación borra en cascada sus comentarios y reacciones, pero no su fila en `audiences` (`posts` apunta a ella, migración 0048): hay que limpiarla.
- El feed trae todas las publicaciones de una vez, sin paginado, ordenadas por fijadas y después por fecha (`feed_for` en `src/comms.rs`).
- No hay ejecutor de tareas en segundo plano.
- Los reconocimientos crean publicaciones del Muro desde `src/culture.rs`, a nombre de quien reconoce.
- Diferencias de la referencia (`design/muro-humand/`, `research/humand/colaborador.md` §1) con las specs; valen las specs: la referencia tiene «Copiar enlace», «Silenciar notificaciones» y «Reportar» en el menú, un botón de estadísticas, «Me gusta» en los comentarios y «Visto por N» como botón para todos.

L3 — Decisiones del usuario (27/12, preguntas y opciones elegidas, verbatim):
- «¿Quién puede eliminar publicaciones ajenas y fijar publicaciones en el Muro?» — «Permiso nuevo «Moderar el muro» (recomendado)».
- «¿Quién ve el «Visto por N» y la lista de quiénes lo vieron?» — «Número: todos; nombres: autor y moderadores (recomendado)».
- «¿Qué reacciones ofrecemos?» — «Seis fijas con emoji, una por persona (recomendado)».
- «¿Qué entra en este módulo además de los siete issues?» — «Lo mismo en Noticias», «Paginado del feed («Cargar más»)», «Editar y eliminar comentarios».

L4 — Diseño (27/12), en `design/muro-interaccion/`, pendiente de OK del usuario: `01-tarjeta-y-menu.html` (S1, S2, S8, S11), `02-reacciones-y-respuestas.html` (S3, S5, S10, S11), `03-visto-por.html` (S4, S9), `04-encuesta.html` (S6) y `05-programar.html` (S7); los valores de S12 están repartidos en los cinco. Detalles que el diseño fija y ninguna spec dice, para confirmar junto con S12:
- La última fijada va primero.
- Se muestran tres comentarios y dos respuestas antes de «Mostrar N … más», y no se responde a una respuesta. El contador de comentarios incluye las respuestas.
- Eliminar un comentario elimina también sus respuestas; quien modera puede eliminar comentarios ajenos.
- Con encuesta, el texto de la publicación es opcional: alcanza con la pregunta y dos opciones. Antes de votar se ve el total de votos, y el autor también tiene que votar para ver los resultados.
- Mientras está programada, una publicación también puede cambiar de audiencia.
- La lista de «Visto por» no dice cuándo la vio cada persona.

L5 — OK del usuario al diseño y a S12 (27/12, pregunta y respuesta, verbatim): «¿Ese «ok» es el visto bueno al diseño de Muro con mis propuestas (Noticias incluida y cubierta por «Moderar el muro»; encuestas sin nombres y con la pregunta bloqueada al haber votos; reconocimientos eliminables solo por moderadores)?» — «Sí, aprobado así».

L6 — A quién se le puede dar «Moderar el muro» (27/12, decisión del padre derivada de S8). El usuario eligió un permiso justamente para poder delegar la moderación en otro rol: desde la pantalla de roles se le puede dar a Líder y a Colaborador, y de entrada solo lo tiene Administrador.

L7 — T2 como quedó (27/12; commits 34fd7e7, afc6387). El permiso es `comunicacion.moderar` («Moderar el muro»). `delete_post` elimina en una sola transacción las reacciones, los comentarios, la publicación y su audiencia, en Muro y en Noticias: puede su autor y quien tiene el permiso; a quien no la lee le responde que no existe. La migración 0049 agrega `posts.automatic`, que marca las publicaciones de un reconocimiento, y esas las eliminan solo los moderadores. Review `review-0db0b1917ce2cdcb` aprobada, con dos lentes y una sugerencia: una tarjeta cuya publicación ya se había eliminado en otro lado queda en pantalla hasta que el feed se refresca (se cierra en T3). La suite completa del padre sobre 34fd7e7 falló en las dos pruebas de esquema, que no conocían la columna nueva; se corrigió en afc6387.

L8 — Pedido del usuario desde el lienzo de diseño (27/12, verbatim): «Implement the design artboard design/muro-interaccion/01-tarjeta-y-menu.html». Se entrega con T2 a T5 y quedó marcado en curso en `design/muro-interaccion/handoffs.json`.

L9 — T3 como quedó (27/12; commit 3092eb4). `edit_post` deja que solo el autor cambie el texto de su publicación, y el título de una noticia que tiene uno, en Muro y en Noticias; la publicación automática de un reconocimiento no se edita, y guardar el mismo texto no escribe nada. La migración 0050 agrega `posts.edited_at`, que solo sirve para mostrar «editada»: el feed conserva su orden. El editor ocupa el lugar del texto en la tarjeta, y editar o eliminar una publicación que ya no está refresca el feed y lo dice (cierra la sugerencia de L7). La suite completa de la biblioteca pasó, con 1872 pruebas. Review `review-ac3dd1ad240404f9` aprobada, con dos lentes y dos advertencias que se cierran en T4: editar no volvía a controlar el permiso de publicar, y elegir «Editar» en otra tarjeta descartaba sin aviso un borrador sin guardar.

L10 — T4 como quedó (27/12; commit 4940452). `edit_comment` deja que solo el autor cambie su comentario y `delete_comment` lo elimina: su autor o quien tiene «Moderar el muro», en Muro y en Noticias; a quien no lee la publicación le responde que el comentario no existe, y guardar el mismo texto no escribe nada. La migración 0051 agrega `post_comments.edited_at`, que solo sirve para mostrar «editado»: los comentarios conservan su orden. Cierra las dos advertencias de L9: editar pide hoy lo mismo que publicar o comentar, y un editor con cambios sin guardar se conserva cuando se elige «Editar» en otro lado. La suite completa de la biblioteca pasó, con 1895 pruebas.

L11 — T5 como quedó (27/12; commit 3315d72). `pin_post` fija y desfija una publicación desde su menú, en Muro y en Noticias, solo para quien tiene «Moderar el muro»; a quien no la lee le responde que no existe, y pedir lo que ya está no escribe nada. La migración 0052 agrega `posts.pin_seq`, que toma su valor de una secuencia (la última fijada va primero, nunca por la hora), y el CHECK `posts_pin_check`, por el que `pinned` y `pin_seq` dicen siempre lo mismo. Los textos son los del diseño, y si algo se puede editar (`editable`) lo decide el servidor. La suite completa de la biblioteca pasó, con 1910 pruebas. Review `review-39466f25e8f84486` aprobada, con tres lentes y una advertencia: el CHECK es incompatible con el binario anterior durante un despliegue gradual. Se acepta: Nexo nunca corrió en producción y los despliegues son con el servicio detenido.

L12 — El orden del feed (27/12, decisión del padre en T6). El feed ordenaba lo no fijado solo por `created_at`, la hora del reloj, que puede repetirse: no alcanza para saber dónde sigue una página. La migración 0053 agrega `posts.seq`, que toma su valor de una secuencia al publicar; las publicaciones que ya existían se numeran por `created_at` y, en el mismo instante, por `id`, y conservan su orden. El feed se lee por `seq`, la última publicada primero, y `pin_seq` sigue siendo solo el orden de las fijadas. Para T12: una publicación programada toma su `seq` al crearse, así que va a necesitar uno nuevo cuando aparezca, a su hora; cómo se lo da se decide en T12.

L13 — Regla del feed en páginas (27/12, T6). Cada página trae hasta 10 publicaciones, como las otras listas; la primera viene con la pantalla y trae además todas las fijadas, que no se repiten en las siguientes. Después de publicar, eliminar, editar, fijar, comentar o reaccionar, el feed se vuelve a leer desde arriba y hasta donde estaba cargado, página por página: lo que cambió queda como dice el servidor, no se pierde ninguna página cargada, nada se repite y «Cargar más» sigue desde ahí. Una publicación desfijada vuelve a su lugar, que puede estar más abajo de lo cargado: en ese caso sale de la pantalla hasta que se carga su página.

L14 — Verificación en el navegador de T2 a T5 (27/12, sobre 3315d72; Chrome sin ventana, 1440x900 y 390x844, contra `01-tarjeta-y-menu.html`). El artboard sigue «en curso» hasta que pase entera.
- Pasó: los menús y sus textos según quién mira; el teclado; eliminar con su diálogo, y que el valor de un segmento usado solo por esa publicación se pueda eliminar después; fijar, desfijar y el bloque de fijadas según la audiencia; toda la edición en Noticias; los pedidos forjados como colaborador, rechazados y sin cambiar nada.
- Falló, en el Muro: al guardar una publicación o un comentario editado, el servidor guardaba el cambio pero la página quedaba muerta hasta recargarla (16 de 16 veces).
- Falló, a 390 px: los ítems del menú, el botón «…» de una publicación, y los botones del diálogo de eliminar y del editor medían menos de 44 px.
- Falló, frente al artboard: los avisos de fijar y desfijar, el botón del menú (vertical y azul, sin fondo mientras está abierto) y el diálogo de eliminar (ancho, línea y tamaño del título).

L15 — Correcciones de L14 como quedaron (28/12; commit 739b4ba). Falta probarlas en el navegador.
- La página que moría al guardar: el Muro armaba las tarjetas nuevas antes de que leptos sacara de la pantalla las anteriores, y las anteriores, al cerrarse el editor, leían señales propias ya eliminadas. Ahora lo que dice si el editor está guardando o puede guardar (`waiting` y `blocked`) vive en `EditUi`, el estado de la página, y si una tarjeta muestra su editor es un `ArcMemo`, que dura lo que dura quien lo lee.
- A 390 px, 44 px para los ítems del menú (de toda la app), el botón «…» y los botones del diálogo de eliminar y del editor. Los avisos de fijar y desfijar y el botón «…» son los del artboard; el pie del feed dice «Cargando…» y no muestra cantidades ni «Volver arriba». Las horas del Muro y de Noticias son las de la zona horaria de la empresa.
- La suite completa de la biblioteca pasó, con 1928 pruebas.

L16 — Review de T6 (28/12). `review-0b1c94cd663f33d1` aprobada, con tres lentes y cuatro hallazgos:
- Después de cada cambio, el feed se volvía a leer con un pedido por página cargada: ahora es uno solo, `feed_again`, que trae desde arriba hasta donde estaba cargado, con un máximo de 100 publicaciones además de las fijadas. Con más que eso, el feed vuelve a la primera página y «Cargar más». Reemplaza el «página por página» de L13.
- Una publicación fijada por otra persona entre dos de esas páginas desaparecía aunque el total la contara: se cierra con lo anterior, porque las publicaciones, las fijadas y el total se leen en un mismo instante de la base.
- Si no se podía volver a leer, el error ocupaba el lugar del feed: ahora lo que está en pantalla queda, y un aviso arriba dice por qué no se actualizó, con «Reintentar». Si falla la primera carga, se ve el error como antes.
- El cursor es `posts.seq` tal cual, de una secuencia que comparten todas las empresas: los saltos entre números dejan estimar cuánto se publica en total, y nada más. No se cambia en esta unidad; queda pendiente un cursor opaco o una secuencia por empresa.

En la misma unidad, el diálogo de eliminar quedó como el artboard (`compact`, en `Dialog`), y las horas de los reconocimientos y de los canjes son las de la zona horaria de la empresa.

L17 — Una sola tarjeta y review de L16 (28/12, T6b). Falta probarlo en el navegador.
- Noticias tenía su propia tarjeta, con el aspecto viejo (sin avatar, con fondo de color, la reacción ❤️ y los comentarios en un `<details>`), y la verificación en el navegador la marcó como diferencia con el diseño aprobado, que dibuja la misma tarjeta en los dos lados. Ahora es la del Muro (`PostCard` en `src/muro/feed.rs`), con el mismo estado de página (`FeedUi`), y la vieja se eliminó: las reacciones, las respuestas y las vistas (T7 a T9) se hacen una sola vez. Reemplaza lo que dice L2 de los dos componentes.
- Lo propio de una noticia es lo que dibuja el diseño: la línea azul a la izquierda y «Fijada» junto a la fecha. Los textos del menú y del diálogo ya eran los de Noticias. La página conserva su título, su editor y su estado vacío. Con la tarjeta del Muro, una noticia larga se muestra recortada con «Ver más», y su comentario se escribe con hasta 2000 caracteres, que es lo que el servidor ya aceptaba.
- Review `review-da2714d2627711c5` de `0971d04`, aprobada, con tres lentes y dos advertencias de lo mismo: si un cambio se guardaba pero el feed no se podía volver a leer, el editor quedaba bloqueado en pantalla hasta que «Reintentar» funcionara o se recargara la página, y de un comentario nada decía que se había guardado.
- Corrección: en ese caso, lo que está en pantalla, hasta donde estaba cargado, se vuelve a armar con el texto guardado y su «editada» o «editado», el editor se cierra, y el aviso con «Reintentar» queda. «Cambios guardados.» se dice también de un comentario, solo en ese caso: cuando el feed se vuelve a leer, el diseño no lo dice. Vale para todo lo guardado desde la última lectura, aunque ya se esté editando otra cosa.

L18 — Segunda verificación en el navegador y T7 como quedó (28/12). La verificación fue sobre `0971d04` (Chrome sin ventana, 1440x900 y 390x844). El artboard 01 sigue «en curso».
- Pasó: guardar un cambio ya no deja muerta la página (168 de 168 veces; antes, 0 de 16); los 44 px; los avisos y el diálogo como en el diseño; las horas en la zona de la empresa; el paginado (10 por página, sin repetir ni saltear, un solo `feed_again` por acción, y una falla deja las tarjetas con «Reintentar»); la audiencia en todas las páginas; 17 pedidos forjados, rechazados.
- Falló: eliminar una tarjeta de la tercera página llevaba al principio (el foco iba al título); un comentario escrito y sin enviar se perdía al reaccionar en otra tarjeta; sin conexión se leía el error en inglés.
- Menores: reaccionar sin conexión en Noticias no decía nada; una reacción guardada no se veía si el feed no se podía volver a leer; «Cargar más» (40 px) y «Reintentar» (32 px) a 390 px; el foco se perdía después de comentar, de «Reintentar» y de la última página; en Noticias, «Cargar más» quedaba a 40 px de la última tarjeta, y no a 16 px. Frente al artboard quedan el lugar y el aspecto de los avisos y la × azul del diálogo, que son del kit compartido (`src/ui/`), y el tamaño del título «Muro».
- T7 (commit 8257f17): la migración 0054 agrega `post_reactions.kind`, y los «me gusta» que ya existían pasan a ser 👍. `toggle_reaction(post_id, kind)` pone una de las seis, reemplaza la que la persona tenía o, si es la misma, la quita: una por persona y por publicación. La tarjeta, en Muro y en Noticias, muestra un contador por emoji y el botón que abre el selector; 😮 se llama «Me asombra», como dice el diseño. La suite completa de la biblioteca pasó, con 1947 pruebas. Review `review-e8638e8b1ec9281e` aprobada, con tres lentes y dos advertencias que quedan pendientes: la 0054 es incompatible con el binario anterior durante un despliegue gradual, y reaccionar ahora necesita la página ya activa en el navegador, cuando antes era un formulario que se enviaba solo.
- Lo que falló y los menores, salvo lo que es del kit y el título, se corrigen en la unidad que sigue a T7. Esa unidad se interrumpió una vez, sin informe, y se retomó desde lo que había quedado sin commit. Falta probarla en el navegador.

L19 — Correcciones de L18 como quedaron y su review (28/12). Falta probarlas en el navegador.
- `f7cf6f8`, retomada de la unidad interrumpida: al eliminar, el foco va a la tarjeta de al lado y la página no se mueve; lo que se escribe en un comentario y no se envió vive en el estado de la página (`CommentUi`); los errores se dicen en español desde un solo lugar (`src/muro/refusal.rs`); una reacción guardada se ve aunque el feed no se pueda volver a leer; el foco vuelve después de comentar, de «Reintentar» y de «Cargar más»; y los botones del paginado miden 44 px en el teléfono. La suite completa de la biblioteca pasó, con 1966 pruebas.
- Review `review-b33b74110322cc36` de `f7cf6f8`, aprobada, con dos lentes y seis hallazgos que no bloquean. Esta unidad los cierra:
  1. Un comentario publicado no se veía si después el feed no se podía volver a leer, y nada decía que se había guardado: quien lo escribió podía publicarlo dos veces. Ahora `add_comment` contesta el comentario como lo dice el feed; en ese caso se agrega a su tarjeta, se dice «Comentario publicado.» y queda el aviso con «Reintentar».
  2. Lo escrito y sin enviar se perdía si su publicación no volvía en una lectura del feed con más páginas debajo (por ejemplo, una fijada vieja que se desfija). Ahora solo se olvida si el feed se leyó hasta el final, si la publicación se eliminó desde esa página, o si el servidor dijo que no existe; si no, espera a que «Cargar más» traiga la tarjeta. Hay a lo sumo un borrador por publicación en la que se escribió desde que se abrió la página, y por eso no lleva otro límite.
  3. Una falla del servidor se leía como un problema de conexión. Ahora, si el pedido no llegó: «No pudimos conectarnos. Revisá tu conexión y volvé a intentar.»; si llegó y falló: «Algo falló de nuestro lado. Volvé a intentar en un momento.»; lo decide la clase del error. Un rechazo conserva su texto, y se sigue reconociendo por la mayúscula inicial, como en `leaves::failures::is_refusal`: una falla de la base llega con la misma clase de error que un rechazo. Está documentado en los dos lugares, y una prueba verifica que coinciden.
  4. `ReactUi.unread` se llama `pending`, y cada reacción dice en qué estado está: en camino, o guardada y sin leer (`Stage`).
  5. `Pages::new` toma `refresh` de `DeleteUi`, que ya lo tenía, y no lo recibe aparte.
  6. Este registro.
- Con esto, la suite completa de la biblioteca pasó, con 1971 pruebas.

L20 — T8 como quedó (28/12). Falta su review y probarlo en el navegador.
- Se sigue el diseño aprobado, y no «las últimas primero» del pedido del padre, que lo confirmó: se ven los tres primeros comentarios y las dos primeras respuestas de cada uno, del más viejo al más nuevo, y «Mostrar N … más», debajo, trae los que siguen. No se responde a una respuesta desde la pantalla; si alguien lo pide igual, el servidor la pone bajo el mismo comentario. El contador de comentarios incluye las respuestas.
- Diferencia con el artboard: allí «Mostrar N … más» trae todo el resto; acá trae de a 10, y el botón dice cuántos trae esa vez.
- La migración 0055 agrega a `post_comments` el orden (`seq`, de una secuencia; los que ya existían, por `created_at` y después por `id`) y el comentario al que se responde (`parent_id`). Que haya un solo nivel, en la misma publicación y empresa, lo asegura una clave foránea compuesta con dos columnas generadas, y no un trigger: vale también con dos pedidos a la vez y del lado del comentario que ya tiene respuestas. No borra nada en cascada: eliminar un comentario elimina antes sus respuestas, en la misma transacción, y la confirmación dice cuántas son.
- El feed trae solo los primeros de cada hilo y cuántos faltan; `more_comments` trae los que siguen a un lugar, con el permiso y la audiencia de la publicación. Al volver a leer el feed, un solo pedido trae cada hilo hasta donde estaba abierto, con un máximo de 100 por hilo: con más, sigue «Mostrar N … más», y de un comentario publicado más abajo que eso se dice «Comentario publicado.».
- Lo que se escribe en una respuesta vive en el estado de la página, uno por comentario, y se olvida con «Cancelar» o cuando se sabe que su comentario ya no está. «Responder» en otro comentario cierra el que no tiene nada escrito y deja el que tiene. Escape cierra solo si no hay nada escrito.
- Después de «Mostrar N … más», si el botón se va, el foco pasa al primero que trajo, como en «Cargar más» (L19); el artboard, en las respuestas, lo lleva a «Responder».
- La suite completa de la biblioteca pasó, con 1999 pruebas.

L21 — Tercera verificación en el navegador (28/12). Fue sobre `f7cf6f8` (Chrome sin ventana, 1440x900 y 390x844). `2b97ea4` y T8 (`0ddf6af`) todavía no se vieron en un navegador.
- Pasó: eliminar conserva el lugar de la página (de 6514 a 6514 a 1440, y de 6896 a 6896 a 390) y pone el foco en la tarjeta de al lado; lo escrito y sin enviar sobrevive a otras 13 acciones; los errores se leen solo en español (sin conexión, con el pedido bloqueado y con un 502); las reacciones (una por persona, 20 seguidas, el selector con mouse, con el dedo y con teclado, y los nombres Me gusta, Me encanta, Aplausos, Festejo, Me divierte y Me asombra); la tarjeta única en Noticias; y lo que ya andaba.
- Falló:
  1. Escribir un comentario perdía el foco cuando llegaba la nueva lectura del feed por una acción en otra tarjeta: pasaba al «Reaccionar» de esa otra, y el resto de lo que se escribía se perdía (de 40 letras quedaban 1 sin demora agregada, 4 con 300 ms y 23 con 900 ms). El editor de una publicación lo perdió una vez de tres.
  2. El selector de reacciones se cortaba abajo de la ventana cuando el botón estaba a 30–60 px del borde (de 818 a 898 px en una ventana de 844, y de 874 a 954 en una de 900): siempre se abría hacia abajo.
  3. El foco caía en `body` después de un «Cargar más» que no era el último, con mouse o con Enter.
  4. Menos de 44 px a 390 px, donde los artboards dibujan 44: «Enviar» y «Ver más» (32 px); el campo del comentario, «Comentar», el contador de comentarios y «Ver todas» (40 px). Es lo único que le falta al artboard 01.
- Menores: el segundo clic de un doble clic en un emoji llegaba a lo que estaba debajo y abría los comentarios; comentar una publicación eliminada en otro lado decía «La publicación no existe.» y dejaba la tarjeta; a 390 px, el diálogo de eliminar tiene 24 px a los costados y el diseño dibuja 16; y el selector, al abrirse, tiene que decir «Elegí una reacción».
- Review `review-3cfda59d89fe4c37` de `2b97ea4`: aprobada, con una lente y sin hallazgos.

L22 — Correcciones de L21 como quedaron (28/12). Falta su review y probarlas en el navegador.
- El feed ya no se arma de nuevo en cada lectura: cambia en su lugar, y solo se vuelve a armar la tarjeta de lo que dice otra cosa (`Pages::key`). Donde se está escribiendo no se toca, salvo que esa misma publicación haya cambiado.
- El foco vuelve a lo que corresponde a la acción solo si la persona no lo puso en otro lado (`next`, en `src/muro/focus.rs`). Si lo puso, se queda en el mismo control y con lo mismo seleccionado, y lo de la acción se descarta. Si ese control se fue, queda en lo más cercano que lo contenía. Reemplaza lo que dice L19 de cómo vuelve el foco.
- Después de cualquier «Cargar más», el foco va a la primera tarjeta que trajo, sin mover la página; y si falla otra vez, queda en «Reintentar». «Mostrar N … más» no tenía la falla: su botón no se deshabilita.
- El selector de reacciones se abre hacia abajo, que es como lo dibuja el artboard (`.pk`), y hacia arriba solo cuando abajo no entra. El segundo clic de un doble clic no llega a lo que está debajo.
- De los 44 px, T8 ya había corregido «Enviar», el campo, «Comentar» y el contador; faltaban «Ver más» y «Ver todas».
- Comentar o responder en una publicación eliminada en otro lado saca la tarjeta y dice «La publicación ya había sido eliminada.»; y el diálogo de eliminar tiene 16 px a los costados en el teléfono.
- La suite completa de la biblioteca pasó, con 2010 pruebas.

L23 — Review de T8 y tres pruebas más estrictas (28/12). Solo cambian pruebas.
- T8 se revisó en dos partes, las dos aprobadas: el código, `review-c7f3b065055c9345`, con tres lentes; y las pruebas nuevas, `review-8c1fda91cf788d5c`, con una lente y tres hallazgos, que esta unidad cierra:
  1. La prueba de que un comentario con respuestas no pasa a ser una respuesta lo ponía bajo uno de otra publicación, que ya se rechaza por eso solo. Ahora lo pone bajo otro de la misma publicación, y el caso de otra publicación va aparte, con un comentario sin respuestas.
  2. Las pruebas de que `seq` no se repite ni falta aceptaban cualquier error de la base. Ahora cada rechazo de la 0055 se compara con su código y con la restricción o la columna que nombra: 23505, 23502, 23503 y, en las columnas generadas, 428C9.
  3. La prueba de responder a un comentario mientras se elimina hacía 15 vueltas sin decidir cuál iba primero, y aceptaba los dos finales. Ahora son dos pruebas, una por orden, que lo deciden con el bloqueo de la fila y tienen un tiempo máximo: si la respuesta llega antes, queda guardada y se va con su comentario; si llega después, se rechaza y no se escribe nada.
- Se comprobó en una copia aparte, con las reglas rotas a propósito: las pruebas nuevas fallan donde las anteriores de la migración pasaban, y las dos del orden fallan sin los bloqueos de `src/comms.rs`.
- `89db438` (L22) quedó como dice L22: la suite completa de la biblioteca pasó, con 2010 pruebas, y falta probarlo en el navegador.

L24 — T9 en dos partes: el servidor (28/12). Falta su review; T9 sigue en curso.
- Se partió en dos después de que dos workers se cortaran por inactividad, sin dejar informe. Esta parte es el servidor, con lo que ellos habían escrito; la tarjeta con «Visto por N», el aviso de lo que estuvo en pantalla y el diálogo de quiénes la vieron son la parte siguiente. Hasta entonces nada registra vistas desde la página.
- La migración 0056 agrega `post_views`: una fila por persona y publicación, de la misma empresa las tres (lo aseguran las claves foráneas), con su orden de una secuencia (`seq`) y sin guardar cuándo fue. No borra nada en cascada: eliminar una publicación elimina antes sus vistas, en la misma transacción.
- `record_views` recibe hasta 50 publicaciones. Las que la persona no puede leer, las suyas y las que ya vio se saltean sin decir nada; sin legajo activo no se escribe nada.
- Cada publicación del feed dice cuántas personas la vieron, si quien lee puede preguntar quiénes (`readers`: su autor o quien modera) y si su propia vista falta registrar (`unseen`). Los nombres no viajan en el feed. Quien dio un reconocimiento es el autor de su publicación automática: ve quiénes la vieron y no cuenta.
- `post_readers` da los nombres, de a 10 y con búsqueda por nombre sin distinguir tildes, solo al autor y a quien modera. A quien la lee sin ser ninguno de los dos le responde que no tiene permiso, y a quien no la lee, que no existe. Un legajo desactivado sigue en la lista y en el número.
- Dos vistas a la vez de la misma publicación se escriben una después de la otra (se bloquea su fila): sin eso, un lugar más bajo podía aparecer después de uno más alto, y quien leía la lista por páginas se lo salteaba.
- Hallazgo de la review de `89db438` (`review-d719ef0feb244e70`), corregido: la respuesta a un «Cargar más» se aceptaba con que hubiera alguna página en camino, y una tardía, de un lugar anterior, movía el foco y hasta dónde se había leído el feed. Ahora solo vale la de la página que se está esperando.
- La suite completa de la biblioteca pasó, con 2023 pruebas; queda una sin correr (`#[ignore]`), la de «Visto por N» en la tarjeta, que es de la parte siguiente.

L25 — T9, la pantalla (28/12). Falta su review y probarla en el navegador.
- «Visto por N» está en la tarjeta, en Muro y en Noticias, al final de la fila de las reacciones. Es un botón solo para quien el servidor dice que puede preguntar quiénes (`readers`); para el resto es texto, que no toma el foco. También lo ve quien no puede reaccionar.
- Una publicación cuenta como vista cuando la mitad de su tarjeta estuvo en pantalla un segundo seguido, debajo de la barra de arriba; si la tarjeta es más alta que la ventana, cuando ocupó la mitad de la ventana. El artboard no dice cuánto. Con la pestaña oculta no cuenta (`src/muro/seen.rs`).
- Solo se siguen las tarjetas que el feed marca `unseen`, y cada publicación se avisa una vez desde que se abrió la página. Las de un mismo segundo van juntas, hasta 50 por pedido y un pedido a la vez. Si falla no se dice nada, y van con la próxima que se vea. Si la persona se va antes de ese segundo, se registra la próxima vez que la vea.
- Registrar una vista no vuelve a leer el feed: el número de la tarjeta cambia con la lectura siguiente. Cuando lo único que cambió es quién la vio, la tarjeta no se vuelve a armar (`Pages::key`): cambia el número y nada más, y lo que se escribe ahí no se toca.
- El diálogo es el del artboard: cuántas personas, de qué publicación, búsqueda por nombre, «10 de 43», «Cargar más», sus dos estados vacíos, y toda la pantalla en el teléfono. Hay uno por página. No lee nada hasta que alguien lo abre, y por eso la página no crea ningún recurso para él.
- Lo que el artboard no dibuja: mientras llega, un esqueleto; si falla, por qué y «Reintentar», sin perder los nombres que ya estaban; «Desactivado» junto a quien ya no tiene el legajo activo; y una lupa en la búsqueda sin resultados, que es del kit.
- Al cerrar, el foco vuelve a «Visto por N». Después de «Cargar más» va a la primera persona que trajo, como en el feed (L19); el artboard lo deja en el botón. Si la publicación se eliminó mientras tanto, el diálogo se cierra, la tarjeta sale y se dice «La publicación ya había sido eliminada.».
- El título del diálogo dice la cantidad que el servidor contesta en ese momento, que puede ser mayor que la de la tarjeta hasta la lectura siguiente.
- La suite completa de la biblioteca pasó, con 2041 pruebas y ninguna sin correr.

L26 — Cuarta verificación en el navegador, y T10 (28/12). Falta la review de T10 y probarlo en el navegador.
- La verificación fue sobre `d360d51`. Pasó: escribir mientras el feed se vuelve a leer (160 de 160 veces); el selector de reacciones dentro de la ventana; el foco después de un «Cargar más» que no es el último; los 44 px; lo de `2b97ea4`; y las respuestas (55 de 55 en orden y por páginas, «con 13 respuestas», los borradores se conservan, los pedidos forjados se rechazan, 20 seguidas). La regresión y la comparación con los artboards siguen en curso.
- Falló: eliminar un comentario o una respuesta, abajo en un hilo abierto, movía la página (de 2062 a 607 y de 2194 a 607 a 1440; de 2368 a 707 a 390), porque el foco iba al contador de comentarios de la tarjeta, que estaba fuera de la pantalla. Ahora va a lo que estaba al lado en el hilo: el que sigue o, si no hay, el anterior. Sin ninguno, de una respuesta va a «Responder» de su comentario (o al comentario, para quien no comenta), y del último comentario, al contador. Reemplaza lo que dice el artboard, que lo lleva siempre al contador.
- Review `review-2b5725f61ae4707f` de `a13452e`, aprobada, con tres lentes y sin hallazgos.
- T10, los datos: la migración 0057 agrega `polls`, `poll_options` y `poll_votes`, y `posts.has_poll`, que dice si una publicación tiene encuesta: solo entonces su texto puede quedar vacío (L4), y solo una del Muro puede tenerla. Un voto es una fila por persona y encuesta, por una opción de esa encuesta y de la misma empresa, y no guarda cuándo fue. Nada se borra en cascada: eliminar la publicación elimina antes los votos, las opciones y la encuesta, en la misma transacción.
- Crear: `create_post` recibe la encuesta, y sin ella queda como estaba. La pregunta tiene hasta 200 caracteres y cada opción hasta 100, que el diseño no dice. Se rechazan las opciones vacías y las repetidas (sin distinguir mayúsculas); la pantalla no manda las que quedan en blanco, como en el artboard. El cierre es una fecha y una hora de la zona de la empresa, posteriores al momento del pedido.
- Votar: `vote_poll` pide lo mismo que reaccionar y comentar (`comunicacion.reaccionar_y_comentar`) y un legajo activo; la descripción de ese permiso ahora lo dice. Quien publicó la encuesta vota como cualquiera. Desde el instante del cierre se rechaza.
- Lo que viaja: antes de votar, el total de votos sí y los de cada opción no, como dice L4; después de votar, o del cierre, también los de cada una. Nunca nombres, tampoco para su autor ni para quien modera.
- Los porcentajes suman siempre 100: lo que falta por el redondeo va a las opciones que más perdieron. El artboard redondea cada uno por separado, y tres iguales sumaban 99.
- Lo elegido y sin enviar, y un «Cambiar voto» abierto, viven en el estado de la página (`PollUi`). Un voto guardado se ve aunque el feed no se pueda volver a leer. Si la encuesta cierra mientras alguien vota, se dice «La encuesta ya cerró.» y vienen los resultados.
- Editar: la pregunta y las opciones no se pueden cambiar una vez publicadas, haya votos o no; el editor las muestra y dice por qué. S12 y el artboard dejan editarlas mientras no hay votos: queda pendiente. El texto de la publicación se edita como antes, y con encuesta puede quedar vacío.
- Quien no puede votar ve las opciones y el total, sin controles, que el artboard no dibuja.
- La suite completa de la biblioteca pasó, con 2068 pruebas.

L27 — Fin de la cuarta verificación, reviews de T9 y T10, y T11 (28/12). Falta la review de T11 y probarlo en el navegador.
- La cuarta verificación terminó: la regresión y la comparación con los artboards pasaron a 1440 y a 390 px. Los artboards 01 y 02 quedaron marcados como implementados el 28/12. El salto de la página al eliminar abajo en un hilo se corrigió en `04110e0`; falta comprobarlo en el navegador. T10 quedó como dice L26, en ese mismo commit.
- Review `review-44014a94a145c627` de `788b4e3`, aprobada, con dos lentes y cuatro hallazgos, corregidos acá:
  - Una pestaña que se volvía a mostrar justo antes de que terminara el segundo contaba una vista enseguida. Ahora el segundo se corta al ocultar la pestaña y empieza de nuevo al mostrarla.
  - De una tarjeta más alta que la ventana, la regla podía cumplirse sin que nadie la mirara. Ahora se la mira también al desplazar la página, una vez por cuadro.
  - En el diálogo de «Visto por», una búsqueda que fallaba borraba los nombres. Ahora quedan, con el motivo y «Reintentar» arriba de ellos y sin «Cargar más», porque no son los de esa búsqueda.
  - «Reintentar» no decía que estaba pidiendo, y cada clic mandaba otro pedido. Ahora dice «Cargando…» y no hace nada hasta la respuesta, sin perder el foco.
- De la comparación, el compositor a 390 px: la audiencia y «Alcance» miden 44 px de alto, y «Alcance» empieza donde empieza el nombre.
- Reviews de T10 (`04110e0`), aprobadas: `review-8dace46e466ab45d`, del código, con tres lentes, y `review-5e1eeeb2458d69ae`, de las pruebas, con una. Tres hallazgos, corregidos acá: `create_post` con título y encuesta descartaba el título y decía que había salido bien (ahora lo rechaza y no escribe nada); la prueba de eliminar no llegaba a eliminar como autor; y la descripción de las pruebas prometía el compositor sin comprobarlo.
- T11, editar una encuesta: mientras nadie votó y sigue abierta, su autor cambia la pregunta, las opciones y el cierre desde «Editar», con las reglas de una nueva. La publicación queda «editada» y su audiencia no cambia. Con un voto, o cerrada, el servidor lo rechaza («Ya hay votos: la encuesta no se puede cambiar.», «La encuesta ya cerró.») y no escribe nada, tampoco el texto que venía con ella; el editor deja la encuesta como estaba, para leer, y el texto se puede guardar solo.
- Un voto y una edición a la vez van uno después del otro (la edición bloquea la fila de la publicación, que quien vota también toma): el segundo encuentra lo que hizo el primero y se rechaza.
- Si cambian la pregunta o alguna opción, todas las opciones son otras: quien tenía elegida una de antes no vota algo que no leyó. Se le dice «La encuesta cambió. Elegí de nuevo.» y vienen las nuevas. Si cambia solo el cierre, son las mismas.
- Cerrada, los resultados los ve quien lea la publicación, haya votado o no y pueda votar o no, sin nada para apretar. Ya lo hacía T10; se agregaron las pruebas de los empates, de cero votos (todas en 0 %) y de quien no puede votar.
- Quien modera ve, antes de votar, lo mismo que todos: el total y nada de cada opción. Nadie ve nombres.
- Lo que el artboard no dibuja y no se hizo: cerrar una encuesta a mano y marcar la opción ganadora. Por eso no hay migración 0058.
- Decisiones que el diseño dejaba abiertas: el artboard solo muestra el editor con votos (`#editar-con-votos`) y, en su código, sin votos deja editar los textos de las opciones y no la pregunta; acá se editan las dos, como dice S12, y se agregan y se quitan opciones con los controles del compositor. Con votos tampoco se cambia el cierre. Una encuesta que cerró sin votos no se vuelve a abrir. En el editor no está «Quitar encuesta»: la publicación no deja de tenerla.
- La suite completa de la biblioteca pasó, con 2082 pruebas.

L28 — T12 en dos partes: el servidor (28/12). Falta su review; T12 sigue en curso.
- Se partió en dos después de que un worker se cortara por inactividad, sin dejar informe. Esta parte es el servidor, con lo que él había escrito; «Programar» en el compositor y la pantalla «Programadas» son la parte siguiente. Hasta entonces nada programa desde la página. Su borrador del diálogo (`src/muro/schedule_form.rs`) queda fuera del módulo, sin compilar.
- La migración 0058 agrega `posts.publish_at` (vacío: se publicó al crearla) y deja `posts.seq` vacío mientras la publicación no salió. No tener lugar en el feed es lo único que dice que está pendiente. La base rechaza programar una noticia o la publicación de un reconocimiento, y fijar una pendiente.
- Cómo sale: sin tareas en segundo plano, el primer pedido que lee el Muro o «Programadas», o que publica en el Muro, después de su hora le da el lugar siguiente de `posts_seq` (`come_out`). Queda arriba de lo que se publicó antes y abajo de lo de después, y las que salen juntas van por su hora y después por `id`. Es una sola sentencia que bloquea sus filas: de dos lectores a la vez, el segundo espera y no encuentra nada para hacer. Los lugares ya dados no cambian, así que una página pedida antes sigue donde quedó. La hora solo se compara con la del pedido; el feed nunca se ordena por ella.
- Por qué así y no solo al leer: si además no lo hiciera quien publica (y quien da un reconocimiento), una de las 9:00 que nadie leyó quedaría arriba de otra publicada a las 9:10. La tarjeta lleva la fecha para la que se programó.
- Hasta que sale, no existe para nadie fuera de «Programadas», tampoco para quien modera, para Administrador ni para su propio autor: la regla está en una sola función (`sees`), que usan el feed y todo lo que recibe el id de una publicación o de un comentario.
- `create_post` recibe `publish_at`, un día y una hora de la zona de la empresa. Se rechaza lo que no es posterior al momento del pedido y una encuesta que cierra antes de publicarse. `scheduled_posts` lista las propias por su hora; `edit_scheduled` y `cancel_scheduled` las cambian y las cancelan, solo su autor. Cancelar no pide el permiso de publicar.
- La audiencia de una pendiente se puede cambiar: el artboard lo permite y vale sobre el pedido del padre, que decía que no. Al guardar se valida otra vez, también la que ya tenía: si un valor se archivó o ya no hay nadie, hay que elegir otra. Una vez publicada, ni la audiencia ni la fecha cambian. Editar una pendiente no la deja «editada»: nadie la había leído.
- Una pendiente cuenta como uso de los valores de su audiencia en Ajustes y Segmentación, porque impide eliminarlos: el número puede ser mayor que lo que se ve en el Muro. Y sale igual aunque su autor ya no pueda publicar o se desactive su legajo; ni S12 ni el diseño dicen otra cosa.
- Para la parte siguiente quedó aprobado el enlace «Ver programadas» del aviso, que dibuja el artboard: un enlace opcional en `Toast` (`src/ui/feedback.rs`).
- Review `review-a8b70a4dc8e53f72` de `04dfdae`, aprobada, con dos lentes y sin hallazgos.
- La suite completa de la biblioteca pasó, con 2094 pruebas.

L29 — T12, las pantallas, y una decisión del usuario sobre las que no salen (28/12). Faltan su review y probarlo en el navegador.
- Compositor: «Programar» abre el diálogo con el día siguiente a las 9:00, en la hora de la empresa (`Viewer.now`, que trae `muro_viewer`). Elegida una fecha, queda a la vista con «Cambiar» y «Quitar fecha», y el botón de publicar dice «Programar». Una encuesta que cerraría antes de publicarse no se puede mandar, y dice por qué. El navegador no mira su propio reloj: lo que pasó desde que se abrió la página lo dice el servidor, con las mismas palabras. Después, el aviso «Programada para el …» con «Ver programadas» (un enlace opcional en `Toast`; sin él, los avisos quedan iguales).
- «Programadas» es una página, `/panel/muro/programadas`, y no un estado del Muro: lo que está escrito en el compositor se pierde al ir, como con cualquier otra página. Su entrada, junto al título, la ve quien puede publicar o todavía tiene alguna.
- Se edita en el lugar el texto, la audiencia (con el selector que ya había), la fecha y la hora, y la encuesta, que el artboard no dibuja en el editor. Hay un editor a la vez, y abrir otro no descarta lo escrito. Escape descarta, como en los otros editores.
- Al cancelar, el foco va a la publicación de al lado, y sin ninguna, al título; el artboard lo lleva siempre al título. Una que ya salió, o que se canceló en otra pestaña, deja la lista y se dice.
- Los minutos que se muestran son los de cuando se leyó la página: una que sale mientras está abierta sigue en la lista hasta que se la toca o se recarga.
- El borrador `schedule_form.rs` se adoptó, con pruebas; se le sacó lo que no se usaba.
- Decisión del usuario (S12): si a su hora el autor no tiene un legajo activo o perdió el permiso de publicar, no sale. Reemplaza lo que dice L28. `come_out` lo pregunta en ese momento, con la regla de los permisos (Administrador siempre puede; el resto, como Colaborador). Nadie más la ve; su autor la encuentra marcada, «No se publicó: ya no podés publicar en el Muro.», y solo la puede cancelar. Si recupera las dos cosas, el pedido siguiente que lee el Muro la publica: arriba de lo que salió mientras tanto, con la fecha para la que se programó.
- Review `review-7b712bcf2ae7ab0e` de `5e178a1`, aprobada, con tres lentes y tres advertencias: la de recién y estas dos.
  - Editar y cancelar guardaban y después leían la lista con otra conexión: si esa lectura fallaba, se respondía un error por algo que ya estaba hecho. Ahora se lee en la misma transacción, antes de confirmarla (`labels`, de `src/segments/audience/ssr.rs`, recibe cualquier conexión): si falla, no se guarda nada y se puede volver a intentar.
  - Aceptada, sin cambios: volver a un binario anterior a la migración 0058 mostraría las pendientes. Nexo nunca corrió en producción y cada despliegue detiene todo.
- La suite completa de la biblioteca pasó, con 2112 pruebas.

L30 — Cierre de T12: review de las pantallas y dos diferencias con el artboard (28/12). Falta la review de esto y probarlo en el navegador.
- `02512b7` quedó como dice L29: «Programar» en el compositor, la página «Programadas» y la decisión sobre las que no salen, que está textual en S12.
- La suite completa del padre sobre `02512b7`: 2112 + 5 + 6 pasaron, 1 sin correr, 0 fallaron.
- Review `review-22221669a4e0fb2e` de `02512b7`, aprobada, con tres lentes y dos sugerencias, hechas acá:
  - Cada carga del Muro pedía la lista entera de las programadas (`scheduled_posts`) solo para contarlas. Ahora pide la cantidad (`scheduled_count`): las propias, con la misma regla que la lista, sin leer nada más y sin escribir. No le da su lugar a ninguna: eso lo sigue haciendo el feed. Una cuya hora llegó y que puede salir ya no se cuenta, la haya leído alguien o no; una que no sale, sí. La condición de cuáles salen está escrita una sola vez, para `come_out` y para la cantidad.
  - Nada probaba lo que hace el compositor después de programar. Eso pasó a una función (`sent`, en `src/muro/composer.rs`), con su prueba: vacía el texto, la encuesta y la fecha, dice «Programada para el …» con «Ver programadas», vuelve a pedir la cantidad y no vuelve a leer el feed. Sin fecha, al revés: vuelve a leer el feed y no dice nada.
- Al llegar a «Programadas», el foco va a su título, como en el artboard, sin mover la página. Si para entonces quien lee ya está en otro control, se queda ahí.
- Diferencia con el artboard que queda: después de cancelar una, el artboard lleva el foco siempre al título; acá va a la publicación de al lado, para no perder el lugar en la lista, igual que al eliminar en el Muro (L18), y al título solo cuando no queda ninguna.
- La suite completa de la biblioteca pasó, con 2116 pruebas.

L31 — Quinta verificación en el navegador, y lo que encontró (28/12). Falta la review de esto y volver a probarlo en el navegador.
- La verificación fue sobre `02512b7` (Chrome sin ventana, 1440x900 y 390x844). Pasó, a los dos anchos:
  - La carga y la navegación de Muro, Noticias y «Programadas», con tres usuarios.
  - Qué cuenta como vista: una sola vez, después de un segundo en pantalla, nunca la del autor ni la de una pestaña oculta; las tarjetas más altas que la ventana; un pedido por tanda; y nada a la vista si falla.
  - Quién tiene el botón de «Visto por», `post_readers` forjado que se rechaza, y ningún nombre en los feeds.
  - Crear, votar, cerrar, editar y eliminar encuestas, sin las cantidades de cada opción antes de votar.
  - Programar: escondida hasta su hora por cualquier entrada forjada; sale una sola vez, arriba; la página «Programadas»; y no sale si el autor se desactiva o pierde el permiso («No se publicó: ya no podés publicar en el Muro.»).
  - Eliminar abajo en un hilo ya no mueve la página.
- Falló, y quedó corregido acá:
  1. Un día pasado, en «Programar» y en el editor de «Programadas», mostraba el mensaje del navegador, por el `min` de la fecha. Los dos formularios llevan `novalidate`: siempre contesta la app, con lo que dibuja `#editar-fecha-pasada`. `min` queda como ayuda del calendario. Los demás campos ya tenían su mensaje, y ninguno era `required`.
  2. En «Visto por», después del último «Cargar más», Tab salía del diálogo: el foco estaba en una persona, que Tab no alcanza, después del último control. Ahora, desde algo así, Tab da la vuelta al primero si no queda ninguno después, y Shift+Tab al último si no queda ninguno antes. Es de todos los diálogos y paneles (`trap_tab`, en `src/ui/drawer.rs`); entre controles no cambia nada. «Visto por» es el único donde «Cargar más» deja el foco en una fila; también cierra la salida con Shift+Tab desde su título.
  3. Después de «Publicar» sin fecha, el foco se perdía. Ahora vuelve al texto, como con fecha, si quien publicó no fue a otro lado, y sin mover la página.
- Queda una diferencia con el artboard: «Programar publicación» se abre con el foco en «Cerrar», y allí va al título. El título lo dibuja `Dialog` (`src/ui/dialog.rs`), que no deja darle el foco desde afuera.
- Otra diferencia queda como está: quienes la vieron van en el orden en que la vieron, y el artboard los pone por orden alfabético. Las páginas se piden por la secuencia de las vistas. Se revisa si el usuario lo pide.
- Los artboards 03 y 04 quedaron marcados como implementados el 28/12. El 05 sigue en curso hasta ver corregido el punto 1 en el navegador.
- La tabla de permisos (`src/permissions.rs`) nombra también a `scheduled_count`, que no pide permiso.
- Reviews, aprobadas: `review-22221669a4e0fb2e` de `02512b7`, con tres lentes, y `review-b5ac284a6af93bbb` de `b234947`, con dos y sin hallazgos.
- La suite completa de la biblioteca pasó, con 2118 pruebas.

L32 — Verificación final en el navegador y cierre del módulo (28/12).
- `7d0511f` quedó como dice L31.
- Review `review-e6ad1e7830307d97` de `7d0511f`, aprobada, con una lente y sin hallazgos.
- La suite completa del padre sobre `7d0511f`: 2118 + 5 + 6 pasaron, 1 sin correr, 0 fallaron.
- La verificación final fue sobre `7d0511f` (Chrome sin ventana, 1440x900 y 390x844). Pasó:
  - Los dos defectos de la quinta vuelta: un día pasado muestra el mensaje de la app, en el compositor y en el editor de «Programadas», sin el del navegador y sin mandar nada; y Tab y Shift+Tab no salen de «Visto por», con 13 personas, en Muro y en Noticias.
  - El foco: al título de «Programadas» desde el enlace, desde el aviso y en una carga completa; y de vuelta al texto del compositor después de publicar.
  - La cantidad de programadas, correcta para cada persona, y solo se pide `scheduled_count`.
  - Los diálogos de Muro, Noticias y Segmentación, y el menú del teléfono: el foco da la vuelta adentro y se cierran bien.
  - La regresión: las cargas, cada acción una vez, una encuesta y un voto, y una programada que sale arriba, una sola vez.
  - El artboard 05, comparado en sus 10 estados.
- Los cinco artboards de `design/muro-interaccion/` quedaron marcados como implementados: 01 y 02 sobre `d360d51`, 03 y 04 sobre `02512b7`, y 05 sobre `7d0511f`.
- Entrega: la rama `feat/muro` se sube en el commit que trae esta entrada. Los PR y el merge los decide el usuario.

L33 — Pendientes abiertos al cerrar el módulo (28/12). Nada de esto está hecho.
- En pantallas de administración que este módulo no tocó. Lo encontró la verificación final; no se probó en un binario anterior:
  - En el alta de un usuario, «¿Salir sin crear el usuario?» se abre y se cierra enseguida al apretar Escape después de escribir. Es probable que la misma tecla llegue también a `keys_from_outside` (`src/ui/drawer.rs`).
  - El perfil de un usuario no se cierra con Escape (`src/employees/profile_page.rs` no lo atiende). Al abrir y cerrar el perfil o el alta, el foco queda en el `body`.
  - En `/admin/roles`, cerrar el detalle de un rol con Escape pierde el foco, en vez de devolverlo a su enlace.
- «Programar publicación» se abre con el foco en la × y no en su título: hace falta un `focus_title` opcional en `Dialog` (`src/ui/dialog.rs`).
- Quienes vieron una publicación van en el orden en que la vieron; el artboard los pone por orden alfabético.
- Sin hacer, porque los artboards no lo dibujan: cerrar una encuesta a mano, marcar la opción ganadora, quitar la encuesta de una publicación y volver a abrir una que cerró sin votos.
- De aspecto:
  - Los botones del diálogo de audiencia, que es compartido, miden 40 px en el teléfono.
  - La posición y el aspecto del aviso, la × azul del diálogo y el tamaño de los títulos.
  - El ancho de la columna de Noticias (768 y 600).
  - «Mostrar más» trae 10, y no todo lo que falta.
- Aceptado, porque Nexo nunca corrió en producción y cada despliegue detiene todo:
  - Las migraciones 0049 a 0058 no son compatibles con el binario anterior si los dos corren a la vez durante un despliegue.
  - `posts.seq` y `post_comments.seq` son comunes a todas las empresas: los saltos solo dejan intuir el volumen total.
  - Reaccionar necesita que la página ya esté hidratada.
- En Ajustes, la cantidad de usos de un valor de segmento incluye las programadas pendientes.
- Nunca se comprobó: darle «Moderar el muro» a otro rol, en el navegador; el paso de los «me gusta» viejos a 👍 en una base con datos; ni Safari, Firefox, teléfonos reales o un lector de pantalla.
