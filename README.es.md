<div align="center">

<sub><a href="README.md">English</a> &nbsp;·&nbsp; <b>Español</b></sub>

<br/>
<br/>

<img src="docs/preview.svg" alt="InstantClone, proxy RTMP libre y de código abierto para delay de stream en OBS y multistream (simulcast)" width="100%"/>

<br/>

<a href="https://github.com/Soulhackzlol/InstantClone/releases/latest"><img alt="Descargar para Windows" src="https://img.shields.io/badge/Descargar%20para%20Windows-5ac8fa?style=for-the-badge&labelColor=11141a&logo=windows&logoColor=white"/></a>
<a href="https://github.com/Soulhackzlol/InstantClone/releases/latest"><img alt="Descargar para Linux" src="https://img.shields.io/badge/Descargar%20para%20Linux-1c2129?style=for-the-badge&labelColor=11141a&logo=linux&logoColor=white"/></a>


<a href="#inicio-rápido"><img src="https://img.shields.io/badge/-Inicio%20r%C3%A1pido-1c2129?style=for-the-badge&labelColor=11141a"/></a>
<a href="#funciones"><img src="https://img.shields.io/badge/-Funciones-1c2129?style=for-the-badge&labelColor=11141a"/></a>
<a href="#cómo-funciona"><img src="https://img.shields.io/badge/-C%C3%B3mo%20funciona-1c2129?style=for-the-badge&labelColor=11141a"/></a>
<a href="#control-http"><img src="https://img.shields.io/badge/-API%20HTTP-1c2129?style=for-the-badge&labelColor=11141a"/></a>

<br/>
<br/>

<sub><a href="https://youtu.be/y3aj88gTAOs"><b>▶ Mira el tutorial de instalación</b></a> &nbsp;·&nbsp; Audio en español, subtítulos en inglés</sub>

<br/>
<br/>

<a href="https://github.com/Soulhackzlol/InstantClone/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/Soulhackzlol/InstantClone/ci.yml?branch=main&style=flat-square&label=ci&color=34c759&labelColor=11141a"/></a>
<a href="https://github.com/Soulhackzlol/InstantClone/releases"><img alt="release" src="https://img.shields.io/github/v/release/Soulhackzlol/InstantClone?include_prereleases&style=flat-square&color=5ac8fa&labelColor=11141a&display_name=tag&sort=semver"/></a>
<a href="LICENSE"><img alt="GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-d4d8e1?style=flat-square&labelColor=11141a"/></a>
<img alt="Windows y Linux" src="https://img.shields.io/badge/plataforma-windows%20%7C%20linux-7a7d8a?style=flat-square&labelColor=11141a"/>
<a href="https://alternativeto.net/software/instantclone/about/"><img alt="En AlternativeTo" src="https://img.shields.io/badge/AlternativeTo-listado-5ac8fa?style=flat-square&labelColor=11141a&logo=alternativeto&logoColor=white"/></a>

</div>

<br/>

<div align="center">

### Un delay de stream sin cortes para OBS.

Una señal entra. Un delay con buffer que **armas**, **activas** y **cortas** al vuelo, repartido a todas las plataformas a la vez. Libre y de código abierto.

</div>

<br/>

<div align="center">
<img src="docs/pipeline.svg" alt="Una señal de OBS entra al buffer en anillo en disco de InstantClone, se retiene N segundos y se reparte a Twitch, YouTube, Kick y RTMP personalizado a la vez" width="100%"/>
</div>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Inicio rápido

<sub>El primer arranque abre una bienvenida corta (idioma y tres preguntas rápidas) y un asistente que te guía por todo esto. Los pasos de abajo son lo mismo a mano.</sub>

<table>
<tr>
<td valign="top" width="50%">

**1 · Ejecútalo**

```text
Windows:  descarga instantclone.exe → doble clic.
          o: winget install Soulhackzlol.InstantClone, y luego ejecuta instantclone
Linux:    chmod +x instantclone-*-linux-x64 → ejecútalo.
El panel abre en http://127.0.0.1:7799
```

Esa es toda la instalación. En Windows un icono queda en la bandeja mientras corre; clic derecho para el panel, el dock, un **Corte** de un clic, o **Salir**. Cerrar la pestaña no mata el proxy, solo Salir lo hace. En Linux no hay bandeja, así que el panel es toda la superficie de control y Salir y Reiniciar viven en su pestaña Sistema.

<sub>Al primer arranque, Windows SmartScreen puede decir "editor desconocido" porque la build aún no está firmada. Pulsa **Más información → Ejecutar de todas formas**, o compárala con el `SHA256SUMS.txt` de la release.</sub>

</td>
<td valign="top" width="50%">

**2 · Apunta OBS aquí**

Cierra OBS, pulsa **Registrar en OBS** en la pestaña **OBS** del panel, abre OBS y en **Ajustes → Emisión** elige:

```text
Servicio:  InstantClone
Clave:     main          (vale cualquier texto)
```

**Multi-track via InstantClone** funciona de fábrica en Auto. Tus claves reales van en la pestaña **Destinos**, no en OBS.

<sub>¿Prefieres manual? Servicio <b>Personalizado</b>, Servidor <code>rtmp://localhost:1935/live</code>, Clave <code>main</code>. En Streamlabs Desktop, conéctalo desde esa misma pestaña.</sub>

</td>
</tr>
</table>

**3 · Arma, activa, corta**

<div align="center">
<img src="docs/states.svg" alt="Tres pasos para un delay de stream: Armar llena el buffer mientras sigues en directo, Activar pasa a diferido sin cortes, Cortar vuelve a directo al instante" width="100%"/>
</div>

<table>
<tr><td align="center" width="40"><b>1</b></td><td>Escribe un delay (p. ej. <kbd>15</kbd>s) y pulsa <b>Armar</b>. El buffer se prellena desde la señal en directo sin tocar lo que sale.</td></tr>
<tr><td align="center"><b>2</b></td><td>Cuando ponga <code>ARMED</code>, pulsa <b>Activar</b>. El público salta atrás a un fotograma clave de al menos esa antigüedad, ve esos segundos una vez más y se queda ese tiempo por detrás. Sin reconexión ni corte.</td></tr>
<tr><td align="center"><b>3</b></td><td><b>Corta</b> para volver a directo cuando quieras, o <b>&#9201; Cortar cuando esto se emita</b> para autocortar justo cuando tu reacción llega a los espectadores. Sin contar el delay de cabeza.</td></tr>
</table>

> [!IMPORTANT]
> El Firewall de Windows preguntará al primer arranque porque el proxy escucha en <code>:1935</code> (RTMP) y <code>:7799</code> (web). Permítelo solo en **redes privadas**.

> [!NOTE]
> Windows 10/11 y Linux (x86-64, de 2022 en adelante: Ubuntu 22.04, Debian 12, Fedora, Arch y otros) están soportados. En Linux funciona headless en un VPS o en un escritorio Ubuntu; el panel web del navegador es la superficie de control (no hay bandeja nativa). macOS todavía no está soportado.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Por qué

Quería un buffer de delay para mi propio stream y me puse a buscar. La opción pulida que encontré fue [InstantDelay](https://instant-delay.com/), que es de pago. Prefería algo que pudiera reconstruir desde cero, entender de punta a punta y adaptar a mi setup, así que lo escribí yo.

Una vez existía, acabaron dentro las partes que de verdad quería: un armado/activado real de dos fases (para que el momento de salir con delay sea **sin cortes** en el reproductor del destino), varios destinos a la vez (así hace también de herramienta de multistream / simulcast gratuita, una alternativa autoalojada a Restream), un dock de OBS y un overlay de estadísticas que puedes soltar como fuente de navegador.

<sub>InstantClone es un proyecto independiente, no afiliado ni respaldado por InstantDelay ni sus desarrolladores.</sub>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Funciones

<table>
<tr>
<td valign="top" width="50%">

**🎯 Multistream a cada plataforma**
Haz simulcast de una señal de OBS a Twitch, YouTube, Kick y RTMP personalizado a la vez, una alternativa gratuita y autoalojada a Restream. Activa cada uno por separado y mira el bitrate por destino en vivo. Un **destino de prueba** emite a un receptor diminuto en tu PC para ensayar armar/activar/cortar sin clave y sin que nada salga de tu máquina.

</td>
<td valign="top" width="50%">

**⏱ Corte programado seguro**
**Cortar cuando esto se emita** marca el borde en directo y autocorta cuando ha llegado a los espectadores en todos los destinos. Ideal para reacciones de final de partida sin hacer cuentas de delay.

</td>
</tr>
<tr>
<td valign="top">

**📱 Vertical (9:16) gratis**
En OBS, activa **Enhanced Broadcasting** (**Multi-track via InstantClone** en el servicio InstantClone) y elige tu lienzo vertical (por ejemplo Aitum Vertical) en **Lienzo adicional**, y pon el formato de cualquier destino no-Twitch en **Vertical**. InstantClone envía ese lienzo 9:16 a TikTok, YouTube Shorts o Kick móvil, con o sin un destino de Twitch. Activa el destino Vertical antes de empezar a emitir: sin Twitch, la pista vertical solo se codifica mientras haya uno activo. ¿También en Twitch? El **Formato Dual** de Twitch aporta el mismo lienzo.

</td>
<td valign="top">

**🎚 Audio de VOD + ruteo sin copyright**
Mantén la música en directo pero fuera de la grabación. Un clic añade una segunda pista de audio (con un script de OBS); luego, por destino, eliges la **pista de audio**: Twitch se queda **Ambas**, envías la **Pista 2** limpia a YouTube para esquivar copyright, o la **Pista 1** a Kick.

</td>
</tr>
<tr>
<td valign="top">

**📡 Passthrough de Enhanced Broadcasting**
Cuando OBS pasa a multipista "Auto", InstantClone hace de proxy de la config de Twitch, rutea al endpoint IVS de la sesión y reenvía cada SPS/PPS por pista fielmente para que se encienda la escalera de transcodificado. Los destinos no-Twitch reciben una sola pista limpia y aplanada.

</td>
<td valign="top">

**🔒 Envío por RTMPS (Kick + cualquier `rtmps://`)**
La conexión sube a TLS para URLs `rtmps://`, reutilizando el schannel de Windows ya enlazado, sin una segunda pila TLS. Kick es una plataforma de pega-tu-URL-de-servidor en el asistente, con la ruta `/app` añadida automáticamente.

</td>
</tr>
<tr>
<td valign="top">

**🎛 Dock de OBS + overlays sin código**
Un dock de control 280×340 vive dentro de OBS para no hacer alt-tab a media partida. La pestaña **Overlay** es un Studio: elige un overlay de estadísticas ya hecho, copia su URL, suéltalo en OBS como fuente de navegador, o rediséñalo en vivo.

</td>
<td valign="top">

**⚡ Ajuste de delay en vivo**
Rearma o ajusta el delay arriba/abajo sin desarmar primero, con un solo valor y un botón **Ajustar**. Consciente de la capacidad: rechaza un delay que el buffer no aguanta y te dice exactamente cuántos MB necesita.

</td>
</tr>
<tr>
<td valign="top">

**⌨ Atajos de teclado globales**
Asigna delay on/off, armar, activar, cortar, **cortar cuando esto se emita** y terminar la protección contra crasheos a una combinación que funciona con un juego en pantalla completa por delante. Toda combinación necesita un modificador para que nada se dispare a media partida, una que otra app ya ocupa se marca en su fila en vez de fallar en silencio, y una acción rechazada te llega como globo en la bandeja.

</td>
<td valign="top">

**🎹 Pads y controladoras MIDI**
Mapea las mismas acciones a un pad o un knob, aprendidos pulsando el control en vez de escribir un número de nota. Cada mapeo recuerda de qué dispositivo vino, así dos controladoras pueden mover acciones distintas aunque manden la misma nota, y puedes acotar a qué dispositivo escucha InstantClone.

</td>
</tr>
<tr>
<td valign="top">

**🎬 Streamlabs Desktop**
Conéctalo una vez desde la pestaña **OBS** y sigue saliendo en directo con el botón **Go Live** de Streamlabs, con la sesión iniciada en Twitch. Enhanced Broadcasting y la pista VOD de Twitch siguen funcionando, y lo que sale lo decides tú: YouTube, Kick, cualquier RTMP, con o sin un destino de Twitch.

</td>
<td valign="top">

**🌍 En inglés y español, siempre al día**
El panel, el dock de OBS y la página de inicio de sesión están en inglés y español: elige en el primer arranque o en **Sistema → General**. Cada página sigue los cambios sola, vengan de otra ventana, del dock o de la API, sin F5. La pestaña Logs y los diálogos y la bandeja de Windows siguen en inglés.

</td>
</tr>
<tr>
<td valign="top" colspan="2">

**🛡 Protección contra crasheos**
Si OBS se cuelga o se congela, todos los destinos siguen en directo con una pantalla de reconexión (cinco estilos, con tus colores y tu texto) y audio en silencio, hasta 5 minutos. Cuando OBS vuelve, retoma en la misma conexión desde su primer keyframe, Enhanced Broadcasting incluido: cada pista recibe su propia pantalla y OBS recibe la misma sesión de Twitch. Las pistas HEVC y AV1 mantienen su último fotograma. Termínala antes desde el panel, el dock de OBS, la bandeja, un atajo o un pad MIDI.

</td>
</tr>
<tr>
<td valign="top" colspan="2">

**🧩 Integraciones**
InstantClone habla con Discord, el chat de Twitch, tu móvil, OBS y tus propias herramientas. Puede arrancar con follows, subs, subs regaladas, bits, raids, recompensas de puntos de canal y pausas publicitarias, y con la grabación de OBS, las repeticiones o un micro silenciado. Con un clic añades un aviso de crasheo, alertas de Twitch en pantalla, un comando `!delay`, controles para mods, un botón de highlight que clipea lo que los espectadores vieron de verdad, una tarjeta de Discord que escribe la línea de tiempo de tu stream, capítulos de YouTube, una luz de "en directo" y más, y un editor por pasos cubre el resto, hasta las escenas, filtros, grabación y atajos de OBS, y luces y enchufes inteligentes de tu red (WiZ, LIFX, Govee, Yeelight, Kasa, Shelly, WLED) sin hub. ¿Algo no funciona? El menú de cada integración tiene **Informar de un problema**.

</td>
</tr>
<tr>
<td valign="top" colspan="2">

**💬 Todos los chats en un solo sitio**
El chat de Twitch y los de Kick, YouTube y TikTok de los sitios donde emites, en una sola vista: en un dock de OBS, en una ventana aparte, en el directo y en el deck del móvil. Los demás no piden iniciar sesión, y puedes añadir otros chats (de un amigo, de un co-stream) pegando un enlace. Los emotes se ven como imágenes, también los de 7TV, BetterTTV y FrankerFaceZ, con un icono para cada plataforma y para mods, VIPs y subs. Los comandos funcionan en todos los chats o solo en los que elijas. Conviértelo en un overlay en la pestaña Overlay, página Chat: su estilo, cómo entran y salen los mensajes y qué pasa cuando un mod borra uno. Toca un mensaje para verlo en grande en el directo, o deja que el chat vote escribiendo un número.

</td>
</tr>
</table>

> [!TIP]
> **Registro de OBS de un clic.** El asistente puede añadir una entrada "InstantClone" al desplegable de Servicio de OBS por ti (escribe `services.json` con un `.bak` antes). Solo escribe con OBS cerrado, porque OBS reescribe su lista de servicios al salir; tras un cambio de puerto, una entrada desactualizada se actualiza sola cuando OBS se cierra.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Cómo funciona

<table>
<tr>
<td valign="top" width="50%">

**Dos fases por diseño.** **Armas** un buffer (un tamaño objetivo en segundos). InstantClone lo prellena desde la señal de OBS sin tocar lo que sale. Cuando se llena pulsas **Activar**, y el cambio a diferido es instantáneo en pantalla: el reproductor solo salta del borde en directo al fotograma clave de al menos N segundos atrás, así que el público nunca queda más cerca del directo de lo que pusiste. Esos últimos segundos se ven una vez más: es lo que supone volver atrás en el tiempo.

</td>
<td valign="top" width="50%">

**Cortar es el mismo truco al revés.** Pulsas **Cortar**, InstantClone se alinea con el fotograma clave más cercano al borde en directo, ajusta las marcas de tiempo para que sigan contando hacia delante sin saltos, y continúa. Lo que aún no se había emitido se salta. Sin reconexión, sin fotograma negro, sin corte visible.

</td>
</tr>
</table>

> [!NOTE]
> El buffer del delay vive en disco y se reinicia cada vez que cierras la app, así que nada se acumula entre sesiones. Pide más delay del que cabe y la app te dice exactamente cuánto necesita en vez de atascarse.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Control HTTP

<table>
<tr>
<td valign="top" width="62%">

| | Endpoint | Cuerpo | Qué hace |
|:---|---|---|---|
| <kbd>POST</kbd> | `/arm` | `ms=15000` | Empieza a llenar un buffer de 15 s, hasta 1 hora (`ms=3600000`). Aún no sale. <code>409</code> si OBS no está emitiendo o si el buffer no lo aguanta. |
| <kbd>POST</kbd> | `/activate` | | Activa el delay armado. <code>409</code> si no está listo. |
| <kbd>POST</kbd> | `/disarm` | | Cancela el armado, descarta el buffer sin salir. |
| <kbd>POST</kbd> | `/stop` | | Vuelve a directo (igual que el botón **Cortar**). |
| <kbd>POST</kbd> | `/cut-after` | | Marca el borde en directo; autocorta cuando sale en todos. |
| <kbd>POST</kbd> | `/cut-after/cancel` | | Descarta un corte programado pendiente. |
| <kbd>POST</kbd> | `/delay` | `ms=NNN` | De un tiro: arma y autoactiva en cuanto esté listo. |
| <kbd>POST</kbd> | `/crash-protection/end` | | Termina ya la pantalla de reconexión: todos los destinos terminan. |
| <kbd>GET</kbd> | `/state` | | Instantánea JSON puntual. |
| <kbd>GET</kbd> | `/overlay-state`, `/overlay-events` | | Lo mismo que `/state` y `/events`, solo con lo que un overlay puede enseñar. No piden contraseña: úsalos en una fuente de navegador. |
| <kbd>GET</kbd> | `/events` | | Flujo de estado JSON por server-sent events. Solo push. |

</td>
<td valign="top" width="38%">

<br/>

**Receta de Stream Deck**

En **Integraciones**, añade una que empiece con **Un botón** y haga una **Acción de delay**, y pulsa **Crear una dirección**. Usa esa dirección en la acción **Website** de Stream Deck con **GET request in background** activado, o como petición HTTP en Bitfocus Companion. También funciona con contraseña en el panel, así que no la compartas.

Un plugin que pueda hacer POST puede llamar a la API directamente:

```text
URL:     http://127.0.0.1:7799/arm
Método:  POST
Cuerpo:  ms=15000
```

</td>
</tr>
</table>

<details>
<summary>Respuesta de ejemplo de <code>/state</code></summary>

```json
{
  "phase": "active",
  "armed_delay_ms": 15000,
  "current_delay_ms": 15040,
  "buffer_fill_ms": 15000,
  "ingest_alive": true,
  "egress_alive": true,
  "destinations_alive": 2,
  "destinations_total": 3,
  "stats": { "tags_sent": 184302, "bytes_sent": 1338294104, "cuts": 1, "bitrate_kbps": 6020 }
}
```

</details>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Por dentro

<details>
<summary><b>Interioridades de RTMP + Enhanced Broadcasting</b></summary>

<br/>

- **Handshake RTMP con paridad total con OBS.** `connect` lleva la misma bolsa de capacidades de códec que envía librtmp (`audioCodecs=3191`, `videoCodecs=252`, `videoFunction=1`), el `fourCcList` de Enhanced-RTMP (AVC / HEVC / AV1 / VP9 / Opus / AC-3 / FLAC), `Set Chunk Size` antes de connect, `FCUnpublish → deleteStream` al cerrar, y RTMP Acknowledgement (BYTES_READ_REPORT) al umbral ventana/10 declarado por el par, en entrada y salida.
- **Passthrough de Enhanced Broadcasting a Twitch.** Cuando OBS pasa a multipista "Auto" hacemos de proxy de `GetClientConfiguration` de Twitch, ruteamos la salida al endpoint IVS asignado a la sesión y reenviamos cada SPS/PPS por pista fielmente para que se encienda la escalera de transcodificado sin importar el nivel de cuenta. Los destinos no-Twitch reciben la pista primaria horizontal por defecto; las etiquetas de escalera con `TrackId != 0` se descartan para evitar la tormenta de varios frames por PTS que hace caer el decodificador de YouTube. Los cortes de EB caen en el IDR de la pista primaria (no en el keyframe del peldaño que gane el `partition_point`) para que el decodificador del destino siempre tenga su ancla.
- **Selección del lienzo vertical (9:16).** El lienzo vertical se identifica decodificando el SPS de cada pista por orientación (retrato, mayor área) en vez de confiar en el JSON privado de sesión de Twitch, y se autocorrige según aparece o desaparece el lienzo vertical.
- **Audio de VOD de Twitch, desbloqueado en el servicio InstantClone.** OBS ata su pista de VOD al servicio llamado literalmente "Twitch" (`ServiceSupportsVodTrack == {"Twitch"}`), así que está bloqueada en el servicio InstantClone. Un pequeño script de OBS incluido (`optional-vod-unlocker.lua`, descargado desde el panel) engancha el mismo segundo codificador de audio que usaría la propia pista de VOD de OBS, sin la restricción. Su lector de formato coincide byte a byte con el `flv_packet_audio_ex` de OBS (`AudioPacketType` en el byte 0, `TrackId` en el byte 6). OBS 32.2+ necesita el script; OBS anterior puede usar la casilla de VOD Track integrada (escribimos `EnableCustomServerVodTrack` en el `user.ini` de OBS 32, con `global.ini` como respaldo).
- **Ruteo de audio por destino.** Las pistas no seleccionadas se descartan y la elegida se aplana a una etiqueta de una sola pista estándar (AAC reescrito al `0xAF` legado), espejando el `flatten_multitrack_video` del lado de vídeo. Si la pista elegida no se está enviando, cae a la pista en directo en vez de quedarse en silencio.

</details>

<details>
<summary><b>Buffer, compilación y cobertura de tests</b></summary>

<br/>

<table>
<tr><td><b>RAM en reposo</b></td><td align="right"><code>~2,5 MB</code></td><td width="24"></td><td><b>RAM, 1080p60 + delay</b></td><td align="right"><code>~3,7 MB</code></td><td width="24"></td><td><b>Deps runtime</b></td><td align="right"><code>tokio, bytes, ureq</code></td><td width="24"></td><td><b>Tests</b></td><td align="right"><code>1200+</code></td></tr>
</table>

<sub>La RAM es la columna de memoria del Administrador de tareas para la v0.2.3 en Windows 11: la mediana de 5 pasadas, con un stream de prueba de 6 Mbps, un delay de 15 s y un destino local, sin el panel abierto. Con 25 integraciones, cuatro páginas abiertas, la protección contra crasheos y la transición de delay activadas, son unos 6 MB. Cada vez que dibuja una de esas dos pantallas para tu stream usa unos 30 MB durante unos segundos, con la prioridad de CPU más baja.</sub>

**Buffer.** En disco por defecto (`./instantclone.buf`; una instalación nueva empieza con 300 MB, menos si el disco está casi lleno: unos 6 min 30 s a 6 Mbps, 3 min 50 s a 10 Mbps), fuera de la RAM porque puede llegar a cientos de MB. Lo único en RAM es su índice, unos 2 MB para 10 minutos a 60 fps. El archivo se reinicia en cada apagado limpio, así que nada se acumula entre sesiones, y toda forma de armarlo (panel, dock, API, atajos, MIDI, chat) se niega a armar un delay que el buffer no aguanta en cuanto mide el bitrate de OBS, y dice qué tamaño necesita. El delay llega hasta 1 hora; el tamaño del buffer decide cuánto de eso puedes usar (un delay de 15 min a 6 Mbps necesita unos 690 MB).

**Compilar.** Rust 1.89+ estable. Sin npm, sin submódulos, sin SDKs de plataforma.

```powershell
git clone <repo>
cd instantclone
cargo build --release
.\target\release\instantclone.exe
```

El HTML del panel se minifica en tiempo de compilación con `build.rs` y se incrusta en el binario como texto plano (sin gzip: los antivirus leen los bloques comprimidos como un ejecutable empaquetado). El script opcional de VOD para OBS también va incrustado y se entrega al navegador como descarga "Guardar como", así que siempre coincide con el binario en ejecución y no necesita red.

**E/S de disco síncrona en la ruta caliente de escritura al anillo, por elección.** La escritura con buffer aterriza en la caché de páginas del SO en microsegundos y el kernel vacía en segundo plano, así que la caché de páginas ya es el buffer asíncrono; el índice y los bytes avanzan bajo un solo lock para que un lector nunca vea una etiqueta cuyos bytes aún no están en disco.

**Tests.** `cargo test --release` cubre la máquina de estados (`arm → preparing → ready → active → cut`), detección de IDR de AVC + Enhanced-RTMP, AMF0 (incluido Strict Array + guardia de recursión), round-trip de settings, expulsión del buffer en anillo con protección de lecturas en vuelo, parseo HTTP, política CSRF, pre-flight de puerto, negociación de contenido, caché de cabeceras de secuencia por pista de Enhanced Broadcasting + selección de etiquetas por TrackId, audio multipista + ruteo por destino, parseo de orientación SPS para la selección vertical, la configuración de Enhanced Broadcasting construida a partir de los lienzos y codificadores GPU de OBS, el parcheador de `services.json`, el parser del check de actualizaciones, el SHA-256 hecho a mano (vectores NIST), el lector/escritor de chunk-stream RTMP, la máquina del corte programado, las tablas de atajos y de mapeos MIDI (incluido el dispositivo que distingue dos controladoras), la protección contra crasheos (distinguir crasheo, parada y congelado, el codificador sin pérdidas de la pantalla de reconexión comprobado con ffmpeg, el empaquetado por pista de Enhanced Broadcasting, el AAC en silencio), el motor de integraciones (pasos, plantillas, recetas, chat, tarjetas de Discord, alertas en el stream, la línea de tiempo del stream, acciones y eventos de OBS, Twitch EventSub), y la descarga de autoactualización + verificación de checksum + intercambio del exe. **Más de 1200 tests, todos en verde.** Las páginas tienen los suyos: `node --test web/tests/*.test.mjs`, sin instalar nada. Unos comprueban la lógica de cada página por separado, y uno falla si un texto de la app no tiene español. Los `live-` abren la app compilada en Chrome, usan sus controles como lo haría una persona, y comprueban que cada uno hace lo que dice y que sigue puesto al reiniciar.

</details>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Estado

**Listo para uso diario en Windows.** Lo uso en mis propios streams, y un grupo creciente de streamers lo corre a diario también. CI ejecuta fmt + clippy (`-D warnings`) + más de 1200 tests en cada push, y un commit etiquetado compila y publica una release con un `SHA256SUMS.txt` al lado (todavía sin certificado de firma de código, así que el SO puede avisar al primer arranque).

**Lo áspero, con honestidad**

- **Sin bandeja nativa en Linux.** En Windows hay un icono en la bandeja del sistema; en Linux la superficie de control es el panel web (Salir y Reiniciar están en su pestaña System → About). macOS aún no está soportado.
- **La escalera de transcodificado no está garantizada sin EB.** Solo los Twitch Partner tienen slot de transcodificado siempre; el resto se queda en Source-Only, donde algunos decodificadores por hardware fallan por encima de ~8 Mbps (es el comportamiento de asignación de Twitch, no del proxy). Para una escalera garantizada usa Enhanced Broadcasting; si no, mantén el bitrate cerca de ~6000 Kbps.
- **Servidor HTTP hecho a mano.** Binario más pequeño que con `hyper`, pero soy dueño de toda la superficie HTTP. A revisar si crece.

> [!WARNING]
> Esto es un proyecto hobby que uso yo mismo, no un producto de proveedor. Si emites esports de pago, valídalo contra tu propio pipeline antes de confiar en él una noche de torneo.

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Preguntas frecuentes

<details>
<summary><b>¿Emitir a varias plataformas baja mi calidad?</b></summary>

<br/>

No. InstantClone reenvía la señal ya codificada de OBS a cada destino sin recodificar, así que todas las plataformas reciben la misma calidad que produjo OBS. Lo que sí consume es **ancho de banda de subida**: cada destino recibe el bitrate completo, así que tres destinos necesitan unas tres veces la subida. El panel muestra un aviso de "cuello de botella de subida" y sugiere mantener el bitrate de OBS por debajo del ~80% de tu subida.

</details>

<details>
<summary><b>¿El delay se aplica a todas las plataformas a la vez?</b></summary>

<br/>

Sí. El buffer está antes del reparto, así que cada destino reproduce desde la misma posición retardada. Armar, activar y cortar les afectan a todos juntos.

</details>

<details>
<summary><b>¿Cuánto delay puedo poner?</b></summary>

<br/>

El que aguante el buffer, hasta 1 hora. El archivo de 300 MB de una instalación nueva son unos 6 minutos y medio a 6 Mbps (menos a bitrates más altos). Puedes hacerlo más grande; el panel rechaza un delay que el buffer no aguanta y te dice cuántos MB necesita, así que nunca se atasca en silencio.

</details>

<details>
<summary><b>¿Recodifica o toca mi vídeo?</b></summary>

<br/>

No. El vídeo y el audio de OBS salen tal como los codificó OBS. Solo se reescriben sus contenedores, cuando un destino toma una pista de varias; la imagen y las muestras de audio no se tocan. Lo único que InstantClone codifica por su cuenta es la pantalla de reconexión de la protección contra caídas, que solo se emite mientras OBS no está.

</details>

<details>
<summary><b>¿Dónde van mis claves de stream reales?</b></summary>

<br/>

En la pestaña **Destinos** de InstantClone, nunca en OBS. OBS solo apunta a InstantClone con un servicio y una clave desechable; InstantClone guarda la clave real de cada plataforma y reparte tu señal a todas. Así tus claves están en un solo sitio y activas o desactivas destinos sin tocar OBS.

**Tus claves nunca salen de tu PC.** InstantClone no tiene servidores propios ni telemetría: las claves se guardan localmente en tu máquina y solo se envían a los servidores de ingest de las plataformas a las que elijas emitir. Ejecutar la app no nos envía nada; nunca vemos tus claves, tu stream ni ninguna otra cosa. Es de código abierto, así que puedes verificarlo tú mismo.

</details>

<details>
<summary><b>¿Puedo controlar el delay con un atajo de teclado o una controladora MIDI?</b></summary>

<br/>

Sí, ambas cosas. Seis acciones se asignan a un atajo de teclado global, a un pad o knob MIDI, o a los dos, en **System → Controls**: delay on/off, armar, activar, cortar a directo, **cortar cuando esto se emita** y terminar la protección contra crasheos. Los atajos funcionan con un juego en pantalla completa por delante, así no haces alt-tab a media partida, y toda combinación necesita un modificador (Ctrl, Alt, Shift o Win) para que una tecla suelta no dispare una acción de delay. Los mapeos MIDI se aprenden pulsando el control en vez de escribir un número de nota, y cada uno recuerda de qué dispositivo vino, así dos controladoras pueden mover acciones distintas. Por ahora solo en Windows.

</details>

<details>
<summary><b>¿Funciona con Streamlabs Desktop?</b></summary>

<br/>

Sí. Conéctalo una vez desde la pestaña **OBS** (o durante la configuración inicial), inicia sesión en Streamlabs con Twitch y sal en directo con su botón **Go Live**. No cambias nada dentro de Streamlabs. Si tiene la sesión iniciada en otra plataforma, el panel te lo dice.

</details>

<details>
<summary><b>¿Funciona con StreamElements?</b></summary>

<br/>

Sí. SE.Live es un plugin dentro de OBS, así que conectas OBS como siempre y tus overlays y alertas de StreamElements se quedan donde están. Deja apagado el **Multistreaming** de SE.Live, porque de esa parte ya se encarga InstantClone. El soporte de SE.Live es nuevo, así que si ves algo raro, [abre un issue](https://github.com/Soulhackzlol/InstantClone/issues).

</details>

<details>
<summary><b>¿Funciona en macOS o Linux?</b></summary>

<br/>

Windows 10/11 y **Linux (x86-64)** lo ejecutan. En Linux funciona headless en un VPS o en un escritorio Ubuntu, gobernado desde el panel web (no hay bandeja nativa, así que Salir y Reiniciar viven en la pestaña System → About del panel). Para una instalación expuesta a la red, activa la contraseña opcional del panel y acompáñala de TLS mediante un proxy inverso. macOS aún no está soportado.

</details>

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Contacto

<p>
<a href="https://twitch.tv/s1moscs"><img alt="Twitch @s1moscs" src="https://img.shields.io/badge/Twitch-%40s1moscs-9146FF?style=flat-square&logo=twitch&logoColor=white&labelColor=11141a"/></a>
&nbsp;<a href="https://x.com/s1moscs"><img alt="X @s1moscs" src="https://img.shields.io/badge/X-%40s1moscs-000000?style=flat-square&logo=x&logoColor=white&labelColor=11141a"/></a>
&nbsp;<a href="https://youtube.com/@s1moscs"><img alt="YouTube @s1moscs" src="https://img.shields.io/badge/YouTube-%40s1moscs-FF0000?style=flat-square&logo=youtube&logoColor=white&labelColor=11141a"/></a>
&nbsp;<a href="https://discord.com/users/s1moscs"><img alt="Discord @s1moscs" src="https://img.shields.io/badge/Discord-%40s1moscs-5865F2?style=flat-square&logo=discord&logoColor=white&labelColor=11141a"/></a>
</p>

Pásate mientras lo construyo en directo, o charlemos del proyecto. Reportes de bugs e ideas → [Issues](https://github.com/Soulhackzlol/InstantClone/issues) y [Discussions](https://github.com/Soulhackzlol/InstantClone/discussions).

<br/>

<div align="center"><img src="docs/divider.svg" alt="" width="100%"/></div>

## Licencia

[GPL-3.0](LICENSE). Úsalo, modifícalo, córrelo en el stream que quieras. Si distribuyes una versión modificada (incluido un fork "Pro", un instalador con extras, o un front-end de pago), tu código fuente tiene que salir bajo la misma licencia, públicamente. Construí esto como alternativa libre porque quería una para mí; GPL es lo que mantiene libres los forks también.

Hecho por [s1moscs](https://s1moscs.dev).
