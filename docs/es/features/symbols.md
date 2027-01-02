# Símbolos y bibliotecas

Las bibliotecas de símbolos integradas (IEC, NFPA / JIC, GB, GOST, JIS, CH, técnica de fluidos, P&ID, unifilar) y el editor de símbolos para símbolos propios.

## Biblioteca de símbolos IEC 60617

**Biblioteca de símbolos IEC 60617** (~330 símbolos): bobinas de relé (CA, de
enclavamiento, polarizadas, temporizadores, interruptores horarios, contadores, relés de
sobretensión / subtensión), contactos NA/NC/conmutados (adelantados / retardados, de
paso, con retardo a la conexión / a la desconexión), pulsadores e interruptores de
tirador, de llave, de pedal y selectores con retorno por muelle o con enclavamiento y
diagramas de posiciones, paradas de emergencia con rearme por giro / tirón / llave,
interruptores de leva / de rodillo / de presión / de caudal / de nivel / bimetálicos,
sensores inductivos, capacitivos, magnéticos y fotoeléctricos, fusibles (NH),
interruptores con fusibles y seccionadores con fusibles, seccionadores e
interruptores-seccionadores, interruptores automáticos, diferenciales, guardamotores,
relés de sobrecarga, motores y ventiladores CA / CC / EC, lámparas de señalización,
luminarias (L, N, PE), balizas, sirenas, aparatos de medida indicadores, registradores e
integradores, transformadores de corriente, transformadores monofásicos y trifásicos
(grupos de conexión) y autotransformadores, rectificadores y convertidores, bornes, empalmes y conectores de hilo,
entradas/salidas de PLC, potenciales, puntos de interrupción, y electrónica:
resistencias, condensadores (también polarizados), diodos, diodos Zener y fotodiodos,
LED, transistores NPN / PNP, MOSFET de canal N, tiristor, triac, termistor NTC,
fotorresistencia, optoacoplador y puente rectificador.

## Símbolos de plano de instalación

**Símbolos de plano de instalación** (IEC 60617-11): interruptores unipolares,
conmutadores, interruptores de cruce, dobles y de persiana, regulador de luz, pulsador,
punto de luz, aplique, luminaria empotrada, foco, luminarias fluorescente y de
emergencia, tomas con tierra (simple, doble, triple, con interruptor, protegida contra
salpicaduras, CEE trifásica), caja de derivación, caja de conexión de aparato, tomas de
datos y de antena, elemento calefactor, termostato de ambiente, motor, ventilador,
interfono de puerta, timbre, detector de humo, detector de movimiento, contacto de
ventana o puerta y cuadro de distribución, cada uno con un punto de conexión para el
cable arriba. Las páginas de plano de instalación dibujan un dispositivo con el símbolo de
plano de su artículo (*Símbolo de plano* en los datos de montaje del artículo, comando
`set_plan_symbol`, lista `plan_symbols`) o con el de su tipo.

## Familias de dispositivos

Una **familia de dispositivos** mantiene juntos un dispositivo de una instalación y
todas las formas en que se presenta: una *Toma tipo F*, un *Interruptor de
instalación*, un *Interruptor magnetotérmico*. Tiene

- **variantes**, las formas del dispositivo (toma simple, doble, triple; interruptor
  magnetotérmico de 1 a 4 polos), exactamente una de ellas elegida, cada una un
  artículo propio;
- **opciones**, aquello con lo que puede equiparse (tapa abatible IP44, cargador USB,
  contacto auxiliar), cualquiera de ellas: una marca junto al símbolo de plano, un
  artículo de accesorio, valores de propiedades, disponibles para todas las variantes
  o para algunas (*Disponible para*); las opciones de un mismo grupo se excluyen;
- **dibujos**: un símbolo de esquema y un símbolo de plano de instalación con el
  gráfico común y una capa por variante y opción, y el modelo 3D del artículo de cada
  variante;
- **series de productos** (fabricante, patrón de número de pedido como `{variant}` o
  `{usb?=U|N}`) elegidas por proyecto, y valores de propiedades que toman sus
  dispositivos.

Una familia puede basarse en una familia base y toma sus variantes, opciones y textos
propuestos. Las familias incorporadas cubren los artículos de instalación genéricos
(tomas, CEE, interruptores, luminarias, cajas de conexión, interruptores
magnetotérmicos, fusibles, interruptores diferenciales); las propias se guardan en la
biblioteca del usuario y, cuando se usan, en el proyecto (base de propiedades, archivos
de biblioteca de propiedades). Un dispositivo colocado desde una familia es un
dispositivo de su primera variante; su variante y sus opciones se cambian en sus
propiedades o en su menú contextual (*Familia de dispositivos*), en el esquema como en
el edificio: el artículo, sus accesorios, los símbolos y los puntos de conexión siguen.
Comandos: `list_device_families`, `device_family`, `define_device_family`,
`remove_device_family`, `set_device_variant`, `set_product_series`; `place_installation`
toma `family`, `variant`, `options` y `text`; `device_family` también da los campos
propios de la familia (`own`), para rehacerla campo por campo.
Una familia también se crea paso a paso, como en el editor de símbolos y sin campos ocultos
(plugin `device_families`): `new_device_family`, `set_device_family`,
`add_family_parameter`, `set_family_value` (también su clave, su elección, su lugar, el lugar
de su parámetro y las variantes para las que está disponible), `set_family_variant` (nombre,
clave, lugar y las variantes sobre las que se dibuja), `remove_family_parameter`,
`family_drawing`, `draw_family`, `add_family_body`, `set_family_body` (con `value`: lo que
el valor cambia de un cuerpo heredado), `set_family_connection` (las conexiones
de la familia: nombres y condiciones; sus puntos se colocan solos y solo se mueven) y
`set_family_element` (un elemento de un dibujo bajo una condición, oculto o movido con un
valor, o un punto de conexión movido).

La toma tipo F tiene su tapa abatible (IP44), su cargador USB y su protección contra
sobretensiones (un módulo propio, una posición más) como opciones de cada variante,
en el plano de instalación, en los dibujos del editor de símbolos y en 3D; en el plano de instalación, las marcas *USB* y *SPD* están encima del símbolo, entre la pared y la toma. Una familia base como *Toma de corriente* solo contiene lo que
comparten las familias que se basan en ella: no tiene variante propia, no se ofrece en
el Centro de inserción y aparece bajo *Familias base* en el editor de símbolos. Allí se
crea una familia nueva vacía, como *Copia de esta familia de aparatos* o como
*Familia de aparatos basada en esta*; *Eliminar* quita una familia propia tras
preguntar, una incorporada se restablece a su estado incorporado. Si la familia
incorporada es más reciente que la versión del usuario, el editor de símbolos lo indica
y ofrece *Adoptar la integrada* o *Conservar la mía*.

Las tomas son empotradas o en superficie (grupo de opciones *Tipo de instalación*), con
o sin tapa abatible, IP44 o IP55 (grupo de opciones *Grado de protección*; las cajas IP55
son grises). Un **preajuste** es una combinación con nombre de una variante y opciones de
una familia: la *Toma de corriente exterior* de los tipos F y E es de superficie con tapa
abatible, IP55. El centro de inserción lista cada preajuste bajo su familia, y las
propiedades de un equipo ofrecen los preajustes de su familia; se crean en la *Página
principal* de una familia en el editor de símbolos, junto a su nombre, familia base,
textos sugeridos, valores, series de productos y productos. Los equipos de la antigua
familia *Toma tipo F, exterior / local húmedo* se leen como tipo F con estas opciones. Un
equipo puede tomar otra serie de productos que la que el proyecto eligió para su familia
(*Serie de productos* en sus propiedades): su artículo y la lista de materiales la
siguen. *Nuevo › Familia base* crea una familia sin variantes en la que otras se basan
(elíjala como su *Familia base* en su página principal); una familia integrada forma
parte del programa: no se puede eliminar, solo restablecer tras un cambio.
La *Toma tipo E (FR/BE)* está junto al tipo F, con una espiga de tierra en
lugar de los contactos laterales; los símbolos de plano de instalación de IEC 60617
dibujan ambas igual. El editor de símbolos muestra de dónde viene una familia
(integrada, su biblioteca, el proyecto abierto) y, en su vista 3D, sobre qué se monta
la pieza con el origen de su modelo: el carril de montaje TS35 donde el diseño del
armario la coloca, o la pared.

**Parámetros.** Una familia tiene parámetros con tipo: un número (las tomas de una toma
múltiple, 1 a 4: desde dos su símbolo del plano de instalación lleva un trazo y el número),
elecciones de las que se toma un solo valor (*Tipo de instalación*: empotrado o de superficie,
siempre uno; *Grado de protección*: ninguno, IP44 con tapa abatible, IP55 con tapa
abatible), opciones de sí o no (cargador USB, protección contra sobretensiones) y, al
final, la serie de productos. El centro de inserción y las propiedades los muestran en una
lista desplazable (campo numérico, casilla, elección), el menú contextual *Familia de
aparatos* tiene un submenú por parámetro. En el editor de símbolos las opciones de un
parámetro son una carpeta de capas, ordenada arrastrando dentro de ella; una carpeta cuyas
opciones se combinan tiene *Se excluyen entre sí* desactivado. Una capa puede repetirse por
toma y crecer con el número, y los textos de un símbolo toman los valores del aparato:
`{count}`, `{Degree of protection}`. El modelo 3D de una familia también son
datos: cuerpos (prismas, cilindros, contornos) colocados desde la referencia de montaje,
cada uno con una condición sobre los parámetros, repetido o creciendo con el número; las
tomas se construyen con ellos, y la vista 3D del editor de símbolos lista los cuerpos de
una familia con los ajustes del elegido. La pestaña *3D* de la cinta añade un prisma, un
cilindro o una extrusión, elimina, duplica y ordena el cuerpo elegido y ajusta cómo se
combina con los cuerpos anteriores (*Unir*, *Restar*, *Conservar la parte común*: exacto
para toda forma, un cilindro cortado como el prisma de 24 lados con el que se dibuja) y
cuántas veces está (*Una vez*, *Una vez por número*, *Crece con el número*). Los nombres de
los cuerpos integrados se muestran en el idioma del programa, los del usuario tal como se
escribieron. El editor se abre en su
página de inicio *Biblioteca* con todas las familias como árbol; la ruta sobre el dibujo
(*Biblioteca › Toma › Toma tipo F*) lleva de vuelta, *Vista de la familia* cambia entre
*Vista general*, *2D* y *3D*, y las pestañas de la cinta se llaman igual: *2D* solo en un dibujo y *3D* solo en 3D.

El **centro de inserción** lista las familias como árbol (cada familia y después las que
se basan en ella, bajo su nombre sus parámetros: *Número de tomas 1–4 · Grado de
protección · …*) y las coloca en el esquema; con la vista del edificio activa en una
sala es también el centro de inserción de la sala: las familias y los artículos que van
en sus paredes (tomas, interruptores, luminarias, calefacción, cajas), el dispositivo de
protección para el que los artículos pasan al esquema, la variante y las opciones del
artículo que se está colocando y el texto en su símbolo; un clic en la pared lo coloca a
su altura de montaje (*Insertar › Tomas, interruptores, calefacción* lo abre). También en el esquema, una familia que se está colocando muestra el modelo 3D
de su artículo, su variante y sus opciones antes del clic; *Edición* abre la familia en
el editor de símbolos.

El **editor de símbolos** (*Datos maestros › Editor de símbolos*, o *Editar en el editor
de símbolos* en la base de propiedades) edita las familias y los símbolos de la
biblioteca del usuario y ocupa toda la ventana mientras está abierto; el proyecto
espera. Tiene una cinta como la ventana principal (*Familia de dispositivos*,
*Biblioteca*, *Editar*, *Dibujar*, *Ver*), el dibujo en el centro, a la izquierda el
panel *Estructura* y a la derecha el panel *Parámetros*. Los paneles son
pestañas como las de la ventana principal: arrastrados a otro lugar, divididos,
flotantes como ventana dentro del editor (menú del panel *…*) y acoplados de nuevo;
*Estructura* se cierra con la cruz de su pestaña y se abre de nuevo desde
la cinta. *Estructura* lista lo que muestra la vista: en la vista 3D los cuerpos del
modelo, agrupados por su condición (*Siempre* primero), cada uno con su icono, nombre y
tipo, en un dibujo sus elementos y puntos de conexión; debajo, una pestaña acoplada propia, el panel *Propiedades* muestra las propiedades de lo elegido. Un clic en la lista elige el elemento en la vista, un clic en un
cuerpo en la vista 3D lo elige en la lista (marcado en magenta, como lo elegido en los dibujos).

*Parámetros* muestra cada parámetro de la familia como una carpeta. Un **número** (las
tomas de un bloque de enchufes) tiene un mínimo, un máximo, un valor predeterminado y el
desplazamiento de cada pieza más en los dibujos y en el modelo 3D; las variantes de los
números se crean de él, no se guardan una a una. Una **elección** es *exactamente uno*
(siempre uno de sus valores, el predeterminado si no se elige ninguno, como empotrado o
de superficie) o *como máximo uno* (ninguno o un valor, como el grado de protección);
sus valores son las capas de la carpeta, arrastradas solo dentro de ella, añadidas,
renombradas y eliminadas allí, y solo una se puede marcar. El tipo y el valor
predeterminado se muestran en gris junto al nombre de la carpeta (*Tipo de montaje ·
exactamente uno · predeterminado: empotrado*). Un **sí/no** es una capa (un cargador
USB). *Nuevo parámetro* añade un número, una elección de exactamente uno, una elección
de como máximo uno o un sí/no. La capa base *Gráfico común* es lo que muestra cada
dispositivo de la familia. Cada tarjeta muestra su símbolo de plano de instalación, su
símbolo de esquema y su modelo 3D con los valores mostrados; un clic en la imagen 3D lo
muestra al instante. *Guardar biblioteca* conserva los cambios; cerrar con cambios sin
guardar pregunta si guardar, descartar o seguir, y guardar familias que usa el proyecto
abierto pregunta si reemplazarlas allí.

La vista general de una familia ajusta sobre qué se **montan** sus dispositivos (pared,
techo, suelo, terreno exterior, carril de montaje, placa de montaje de una envolvente;
basada en una familia base toma el de esta) y el **punto cero** de su modelo 3D: el
punto que queda en la referencia de montaje (para un dispositivo empotrado, la
superficie de la pared en el centro de la caja; x a la derecha, y hacia arriba, z fuera
de la pared). La vista 3D muestra el montaje; la herramienta *Elegir punto cero* muestra y fija el
punto cero, con un clic en el modelo o escrito en su pequeño menú; la vista tiene un cubo
de vista arriba a la derecha, sus ejes llamados x (rojo), y (verde) y z (azul). La vista
general lista también las familias basadas en la familia, cada una como enlace.

Como **parámetros**, una familia es su número (`count`), cada elección y cada opción
sí/no: `device_family` los lista con sus valores y valores predeterminados,
`set_device_variant` los toma como `values` (`{"count": 2, "usb": true}`); un
dispositivo nuevo toma los valores predeterminados. La biblioteca del usuario guarda un
archivo JSON legible por familia y por símbolo (`library/families/<key>.json`,
`library/symbols/<key>.json`, su orden en `library/index.json`); una biblioteca de una
versión anterior se adopta en el primer inicio, y sus variantes de números guardadas
pasan a ser el número. Cada elemento dibujado de un símbolo tiene un nombre (`e1`,
`e2`, …): lo que una opción oculta o cambia remite a él por ese nombre y sigue siendo
correcto cuando se reordenan o eliminan elementos.

**Editar una familia.** El panel *Estructura* a la izquierda lista en 3D los cuerpos
del modelo y en un dibujo todos sus elementos, agrupados según cuándo se dibujan
(*Siempre (gráfico común)*, cada valor, *Número > 1*; una capa dibujada una vez por pieza
está marcada *por pieza*). Debajo, el panel *Propiedades*, una pestaña acoplada propia (la línea entre ambos se arrastra), muestra los ajustes de lo elegido: de un cuerpo, de un elemento, si no del valor editado y del
símbolo. Allí un elemento recibe su *Condición*: siempre, a partir de un número de piezas
o con un valor; pasa a esa capa. *Parámetros* a la derecha contiene solo los parámetros:
cada carpeta está cerrada al principio y muestra el modelo 3D, el símbolo del plano de
instalación y el del esquema de su valor predeterminado. El predeterminado de una
elección es su valor de abajo (*como máximo uno*: o ninguno): los valores se construyen
de abajo arriba. *Eliminar parámetro* elimina el parámetro del valor elegido; un solo
valor se elimina con un clic derecho sobre él (*Eliminar valor*). La carpeta del número
tiene el desplazamiento de cada pieza siguiente por dibujo con el menú *Capas por
pieza*, que marca las capas dibujadas una vez por pieza. El área de dibujo edita, la vista previa muestra el resultado. El área de dibujo muestra los elementos de la capa o del valor editados en sus colores y, con *Mostrar el contexto* (el ojo entre los iconos abajo a la derecha del área de dibujo), el resto de la configuración básica rayado gris y amarillo, no seleccionable (lo que se repite por pieza rayado gris y turquesa en transversal); los cuerpos y elementos que cambia el valor editado (adelantados, crecidos, coloreados, elementos cambiados de otras capas) están rayados en gris y violeta y se pueden elegir; cada elemento de una capa se muestra sea cual sea el número, las variables sustituidas por los valores mostrados (con *Sustituir variables*; el campo del texto conserva `{count}`), sin copias. En 3D muestra los cuerpos igual, las piezas siguientes de un cuerpo repetido pálidas (un clic en una elige el cuerpo; un clic alcanza lo que se ve, también donde un cuerpo de otro valor lo recorta), y con *Mostrar el montaje* la pared o el carril de montaje, siempre transparente; las herramientas *Seleccionar*, *Mover* (M, las flechas del cuerpo elegido; de vuelta con V o Esc) y *Elegir punto cero* están en el grupo *Herramienta* de la cinta. *Vista previa* muestra el aparato tal como se inserta, la configuración básica con el valor editado: su modelo 3D en los dos tercios superiores, ambos dibujos uno junto a otro en el tercio inferior, también cuando el panel se reduce. Flota o se acopla a la izquierda o a la derecha con el menú de su pestaña, donde también se cierra; sus iconos activan *Marcar la herencia* (lo heredado rayado gris y amarillo, lo que cambia el valor rayado en gris y violeta; los mismos patrones en las imágenes de las tarjetas y en el área de dibujo), *Marcar las repeticiones* (rayado gris y turquesa en transversal), *Sustituir variables*, *Mostrar el montaje* y *Girar con la vista*, *Piezas* fija el número de piezas solo de la vista previa, el menú *Valores* muestra cualquier combinación de valores (*Todos los valores*: cada sí/no y el valor superior de cada elección; una elección de exactamente uno como elección, de como máximo uno con *Ninguno*, un sí/no marcado; *Como el área de dibujo* vuelve a la configuración básica), y la leyenda aparece solo mientras un color está activo. Su pequeño cubo de vista se pulsa como el grande. Las imágenes de las tarjetas en *Parámetros* son fijas: la configuración básica con solo ese valor; un clic en una tarjeta edita el valor. *Propiedades* muestra el elemento elegido, si no la capa editada con sus dibujos, si no una indicación; los ajustes de los símbolos de una familia están en su vista general. El trazo con el número de las tomas de corriente integradas es una capa propia (*Número > 1 (marca)*), que no se repite cuando *Número > 1* se repite por pieza. Un parámetro entero se mueve con las flechas de su cabecera o arrastrando su asa de seis puntos; los ajustes de un valor, una variante o el gráfico común están en el menú de un clic derecho sobre su tarjeta; el tipo y el valor predeterminado de un parámetro se escriben bajo su nombre; las imágenes de todas las tarjetas empiezan en el mismo lugar. El paso `piece` de un elemento repetido por pieza, en un dibujo como en el modelo 3D, desplaza cada pieza siguiente el ancho de una pieza en lugar de un paso propio; no hay un interruptor propio para ello. La cabecera de una carpeta es gris como los valores, sus valores solo suben y bajan dentro de ella, y una elección no se convierte en valores cada uno sí o no. El color que un valor da a un cuerpo (gris con IP55) se fija en las propiedades del cuerpo mientras se edita el valor (*Color con …*) y aparece allí bajo *Cambiado por valores*. Una familia base que no se coloca no muestra dibujos en sus imágenes; *Parámetros* indica que las familias basadas en ella toman sus parámetros y cuerpos. Un cuerpo o un elemento elegido en la vista 3D o en el dibujo se muestra en la lista de *Estructura*. Los campos de un tamaño, una posición y un paso se llaman x, y y z; los nombres de los puntos de conexión se escriben en el color del texto. El símbolo del plano de instalación se apoya en la pared en su punto cero, la parte superior hacia la pared, mostrado en el área de dibujo como una línea rayada *Pared*; las líneas discontinuas del plano terminan en su primer punto de conexión. Un dibujo anterior está a 4 mm de la pared hasta que *Punto cero en la pared* en la vista general lo mueve allí; *Mover el punto cero* lo mueve más (`draw_family` con `zero`). Con *Mostrar el contexto* el área de dibujo muestra también las capas del número que la configuración básica omite, cada una con el número a partir del cual se dibuja; un clic en un elemento así edita su capa (*Número > 1*) y lo elige. Un doble clic en un elemento rayado del área de dibujo lo cambia en el valor editado. La página de la familia define solo cuántas conexiones hay, sus nombres y condiciones; cada una recibe su punto sola, en el símbolo de esquema encima de su esquina superior izquierda y en el modelo 3D arriba a la izquierda de su frente. Los puntos aparecen en *Estructura* (*Puntos de conexión*), se eligen allí o con un clic en su anillo en 3D y se mueven con sus flechas o arrastrándolos en el dibujo; no se borran, *Volver a la posición automática* en *Propiedades* devuelve uno. Solo *Supr* borra, no la tecla de retroceso. Un cuerpo creado mientras se edita un valor pertenece solo a ese valor. Cada ajuste de un cuerpo puede depender de valores: *Cambiado por valores* en sus propiedades lista los cambios (color, posición, tamaño) cada uno bajo su condición, *Añadir un cambio por un valor* añade uno, rellenado con el valor editado; un cuerpo heredado muestra todos sus ajustes en *Todos los ajustes del cuerpo*. *Repetir* tiene también *Tras las piezas* (desplazado por el número, el módulo de protección contra sobretensiones). Mientras se edita un campo de texto del dibujo o un campo de expresión, las variables (`{count}`, los parámetros) se ofrecen en una lista debajo, las que contienen la palabra escrita; un clic inserta una. Lo heredado se marca como heredado (amarillo) aunque se repita por pieza; el turquesa solo marca las copias en la vista previa. Una copia cuyos cuerpos se han borrado todos tiene un modelo vacío; la pared alrededor de un modelo es tan grande como el modelo. En 3D las
posiciones de los cuerpos cuentan desde el punto cero, cuyos ejes se muestran con el
modelo mientras *Elegir punto cero* está activo, ocultos por sus cuerpos; la vista se mueve con el botón central del ratón y se amplía en el puntero; un cuerpo elegido tiene flechas según x, y y z que lo mueven al arrastrarlas,
ajustándose a los puntos de los demás cuerpos, y *Elegir punto cero* se ajusta a las
esquinas y a los centros de aristas y caras. Las medidas nunca son menores que cero, el
paso de un cuerpo puede ser su propio ancho, altura o profundidad, *Desplazado hacia
fuera* lo saca de la pared (delante de una caja de superficie), las condiciones y los
números se comprueban al escribirlos (el menú *+* enumera los valores con su
parámetro), y la caja de empotrar o de superficie es un cuerpo del aparato como
cualquier otro: puede dibujarse u omitirse, y solo el punto cero fija dónde queda el
aparato en la pared (la vista frontal omite lo que queda detrás de la superficie de la
pared). El tipo E
muestra su espiga de tierra y el tipo F sus contactos de tierra laterales, en 3D y en la
biblioteca.

**Colores (una regla).** Lo propio de la capa se dibuja tal cual; lo que toma sin cambios de la forma base, de la variante sobre la que se construye o de la familia base es azul (*adoptada*), y la leyenda lee la misma tabla que el dibujo. En la forma base nada es tomado: lo que los valores mostrados añaden o cambian es verde. El verde marca lo que está cambiado respecto a lo heredado: lo que cambia el valor o la variante editados (por su capa, una condición, su grupo o una regla por igual; en la forma base, lo que cambian los valores mostrados, como el marco que crece con el número) y lo que una familia construida sobre otra cambió de su base; *Estructura* marca tal elemento o cuerpo (*cambiado en esta familia*). La tarjeta de un valor cuenta todo lo que el valor añade, cambia u oculta. La línea sobre el área de dibujo dice *Ocultos por la opción: n*, *Ocultos en la variante X: n* u *Ocultos en esta familia: n*. Borrar sigue una regla en cada camino (Supr, menú, *Estructura*, en cada nivel, 2D y 3D): en la forma base, o lo que solo existe en el valor o la variante editados, se borra; todo lo demás solo se oculta allí (en Experto con *Visible: No*), con un mensaje que ofrece *Deshacer*, *Borrar por completo* y *Recordar la decisión*. El gris (caras oscuras, líneas y aristas claras) se usa solo dos veces: para las piezas siguientes de lo que se repite por pieza (desde la segunda pieza, discontinuo, también las líneas de los interruptores) y, con *Mostrar lo invisible pálido*, para lo que no pertenece a la variante mostrada o está oculto en ella. La primera pieza de una conexión por pieza (L1) pertenece a la forma base como N y PE. La regla es la misma en el área de dibujo en 2D y 3D, en las imágenes de las tarjetas, en *Otras vistas* y en la leyenda, en cada nivel; *Marcar cambios*, *Marcar lo heredado* y *Marcar las repeticiones* activan el verde, el azul y el gris de las piezas siguientes.

**Resultado, vista y piezas siguientes.** *Resultado* (un icono abajo a la derecha del área de dibujo) muestra solo lo que tiene el dispositivo con los valores mostrados, tal cual: el contexto visible, sin colores, nada pálido; al desactivarlo, los interruptores quedan como antes. *La vista sigue la edición* está activado por defecto: el valor o la variante editada se muestra siempre. Desactivado, el área de dibujo conserva los valores elegidos en *Valores mostrados* mientras se edita otra cosa, y una nota encima lo indica, con *Seguir de nuevo la edición*. Arrastrar una pieza siguiente (2D o 3D) cambia el paso de lo que repite: la pieza n está a n − 1 pasos, así que el paso cambia en lo arrastrado dividido entre n − 1. Una variante que se basa en otra lo dice en su tarjeta y en su configuración (*se basa en …*); se ajusta en *Hereda de*. Borrar un cuerpo de la familia base en una familia que se basa en ella lo oculta solo en esta familia; el área de dibujo 3D lo indica, y *Lo que esta familia hace distinto de su base* lista cada cuerpo oculto con una flecha que lo muestra de nuevo. Los dibujos toman igual, elemento a elemento: una variante nueva empieza solo sobre la forma base (también cuando se crea el dibujo), y *Hereda de* es la única manera de basarla en otra. Borrar un elemento tomado mientras se edita una variante o un valor lo oculta allí (un mensaje ofrece *Eliminar por completo* y *Recordar la decisión*); en una familia que se basa en otra, solo en esta familia, el área de dibujo lo indica, la vista general lo lista con su flecha (`show_family_element`, `remove_family_element` con `on` `schematic` o `plan`), y cambiar un elemento solo hace propio de la familia ese (verde); el contador *n ocultos* los cuenta también. Un dibujo que una versión anterior guardó entero toma desde entonces elemento a elemento. Los interruptores de la vista son iconos pequeños abajo a la derecha del área de dibujo, igual en 2D y 3D, no en la cinta: *Mostrar el contexto*, *Mostrar el montaje*, *Posición sin las reglas* (donde una regla mueve o cambia el tamaño de un elemento con los valores mostrados, su posición sin la regla se dibuja a trazos), *Resultado*, *La vista sigue la edición* y *Otras vistas*; los colores se activan en su línea de la leyenda (el ojo delante; un color desactivado conserva su línea). Un elemento que una regla mueve o redimensiona con los valores mostrados se dibuja y se elige donde la regla lo pone; su propia posición, que editan sus campos y tiradores, aparece discontinua mientras está elegido. Un texto girado se enmarca a lo largo de sus letras. El punto cero de un dibujo se marca donde lo ponen sus reglas. Donde puede haber ventanas (no en el navegador), el editor de símbolos se abre en una ventana propia; cerrarla cierra el editor. Acoplada con el candado, la imagen 3D de *Otras vistas* sigue la dirección de la vista 3D, no su zoom: cada imagen se ajusta por sí misma. La línea bajo el área de dibujo nombra la herramienta, lo que se edita y el paso siguiente; el ratón y las teclas están en la ayuda (*Atajos*), como las explicaciones permanentes de los paneles. Al bajar de Experto se muestra en una imagen cuántas reglas vuelven a ser tarjetas de capas y cuántas siguen siendo reglas, solo lectura con un candado, cada regla en los colores de la vista general.

**Niveles, condiciones y número de piezas.** El editor de símbolos tiene tres niveles, elegidos arriba a la derecha de su cinta: *Básico* (solo la forma básica, sin parámetros), *Avanzado* (por defecto: un valor de un parámetro es una capa que muestra, oculta, añade y cambia cosas) y *Experto* (una condición propia en cada cuerpo, elemento y conexión, `a|b`, `!a`, `count>1` y constantes; lo que Avanzado no puede expresar se muestra allí de solo lectura). Una familia se abre en el nivel que necesita. Mientras se edita un valor, una barra violeta sobre el área de dibujo dice *Capa: IP55 · Lo nuevo y los cambios solo se aplican con IP55* y un marco violeta rodea el área de dibujo; lo que dibujan otras capas es gris y pálido, lo que cambia el valor verde, las piezas siguientes grises y discontinuas. El número de piezas de–a es una propiedad de la familia arriba en *Parámetros* (`set_family_pieces`); un cuerpo o un elemento se repite *Una vez*, *Por pieza*, *Crece con* o *Después de las piezas*, elegido en sus propiedades, ordenadas según sus dependencias (el color solo para un cuerpo añadido). El paso de un cuerpo y de una conexión es un número o, elegido de la lista bajo el campo de cada parte mientras se edita, un nombre: `piece` (una pieza del aparato) y, para un cuerpo, `width`, `height` o `depth`; *Cuántas veces* ofrece `count` y `count-1`, una etiqueta o un texto `{n}`, el número de la copia; una conexión no crece. Una fórmula solo mostrada por debajo de su nivel (*calculado*) tiene el enlace *Editar en Avanzado* o *Editar en Experto*, que pasa allí con el elemento aún elegido. Una conexión tiene potencial, sentido, tensión y sección, tomados de la familia base hasta que se definen (*valor propio*, de vuelta con la flecha) (`set_family_connection`); sobre un carril las entradas quedan arriba y las salidas abajo. Un punto cero puede valer solo para un valor (`set_family_zero`), cuerpos y elementos pueden formar grupos con una condición (`set_family_group`), y `set_family_element` admite `when`, `repeat`, `offset` y `group`. Las herramientas *Seleccionar* (V), *Mover* (M), *Punto cero* (O) y *Conexión* (C) están en el mismo sitio en las pestañas *2D* y *3D*; las conexiones son un anillo rojo con su nombre en 2D y 3D, y *Perspectiva* u *Ortográfica* cambian la vista 3D, que conserva su sitio mientras cambian los valores.

**Diálogos, mensajes y comprobaciones.** *Nuevo* pregunta en el diálogo *Nuevo en la biblioteca* el nombre de la familia y sobre qué se construye, nada o una familia de la biblioteca, de la que hereda parámetros, elementos y dibujos. *Nuevo parámetro* pregunta de una vez el tipo, el nombre, los valores (*+ Valor*) y el predeterminado (`add_family_parameter` con `values`, `keys` y `default`). Después de poner un elemento en otra capa o de eliminar o mover un valor, una variante, un parámetro o una familia, un mensaje breve abajo a la derecha ofrece *Deshacer*. La primera vez que aparecen las capas, el número de piezas o las condiciones, una tarjeta con la primera frase de su ayuda dice qué hacen; *Entendido* la oculta para siempre, *Más en la ayuda* abre el tema. La comprobación *Familias de dispositivos* (`device_families`) señala una condición que no nombra ningún valor de la familia, dos valores de una misma elección exigidos juntos y por tanto nunca ciertos, un valor sin elemento ni cambio, una elección de exactamente un valor sin predeterminado y una conexión colocada fuera del modelo 3D; el editor de símbolos los lista bajo la estructura como *Problemas* o *Indicaciones*. Una familia para pared o techo muestra la pared solo en la variante que nombra la pared. `set_family_connection` admite `at_with` (los valores con los que vale el punto dado por `at`: el punto solo se mueve con ellos) y `terminals` (cuántos conductores admite su borne).

**Grupos, resumen y herencia.** Un elemento repetido por pieza sin condición queda en la forma base: sin capa propia, sin cambio de modo. *Nuevo grupo* sobre la lista de cuerpos (o *Nuevo grupo* como capa de un elemento) crea un grupo visible con el valor editado; un clic derecho en su título lo renombra, fija cuándo es visible o lo elimina, y un cuerpo se pone en un grupo en sus propiedades. La búsqueda y los filtros *Todos*, *Con el valor* (con lo que el valor oculta al final), *Con una condición*, *Heredado* y *Propios* acotan la lista. La página de la familia tiene un *Resumen de las condiciones* (cada cuerpo con la forma base y cada valor: ✔, –, verde si cambiado) y, para una familia basada en otra, *Lo que esta familia hace distinto de su base*, cada punto con una flecha que lo deshace. Mientras se edita un valor, la herramienta *Punto cero* fija el punto cero solo de ese valor (de superficie otro que empotrado), *Restablecer* le devuelve el de la forma base. La ayuda del editor (*Ayuda* en la cinta, o el *?* junto al nivel, a *Parámetros* y a *Estructura*) tiene un tema con imagen para cada uno de estos puntos.

**Familias integradas, punto cero por valor y grupos compartidos.** Los dibujos de las familias de aparatos integradas son dibujos del editor de símbolos (redibujados elemento a elemento con sus operaciones); un aparato de una familia integrada se dibuja con ellos, y la edición de una familia parte de ellos. El interruptor de instalación conserva sus siete variantes. Con la herramienta *Punto cero* sobre la capa de un valor, el valor recibe también en el dibujo un punto cero propio (de superficie otro que empotrado), marcado con un anillo y retirado con *Restablecer*; `draw_family` lo fija con `layer_zero`. En *Experto* el campo *Visible si* muestra los valores por su nombre (un clic quita uno, *+* añade uno, *Claves* escribe la condición con las claves). El paso de un elemento repetido por pieza toma el nombre `piece` de la lista bajo su campo. El paso de una conexión se guarda aparte para el modelo 3D y para los dibujos; su fila dice para cuál vale y muestra el otro. Los ejes de un campo de posición, tamaño o paso siguen en la línea siguiente en un panel estrecho. En 3D la cuadrícula está detrás del modelo, sus líneas por el punto cero; las piezas adicionales dibujadas pálidas conservan su contorno. La ayuda tiene una búsqueda y lista cada tecla de las tablas de los comandos, las herramientas y las demás teclas; su ventana, como cada ventana del editor, conserva su lugar y tamaño y desplaza su contenido. En la estructura la búsqueda y los filtros están sobre una línea, los botones *Desplegar todos los grupos*, *Plegar todos los grupos* y *Nuevo grupo* debajo; una fila soltada en la mitad inferior de otra queda debajo de ella. Un grupo creado, renombrado o con otra condición en 3D o en un dibujo lo es también en los demás (*Nuevo grupo*, encontrado por su nombre). Las familias integradas se crean solo con los comandos del plugin, como las dibuja una persona: pocos cuerpos con nombre en grupos, la toma tipo E construida sobre la tipo F, un modelo 3D para cada familia. `add_family_variant` añade una variante con su clave y su artículo, `set_family_variant` fija también el artículo, `set_family_preset` toma la clave del preajuste y `draw_family` dibuja un arco por tres puntos (`{"Arc": {"a", "m", "b"}}`) como la herramienta arco; un parámetro creado con un nombre toma su clave del nombre. El paso de una conexión en un dibujo admite también `piece`. La ayuda lista cada variable en sus páginas *Condiciones* y *Número de piezas y repetición*.

**Avanzado y Experto, valores y sus marcas.** En *Avanzado* los valores son capas a la derecha: lo que se dibuja, mueve o cambia mientras se edita un valor vale con ese valor, y *Supr* oculta un elemento o un cuerpo de la forma base con el valor (el mensaje *Elemento oculto con IP55* ofrece *Deshacer*). En *Experto* no hay capas a la derecha, solo *Parámetros* y el *Resumen de las condiciones*: una condición se pone en *Visible si* y con *con …* junto al color, la posición y el tamaño (un cambio de ese campo bajo el valor). La forma base es en todas partes la tarjeta de abajo; el campo *Vale en* y el ojo desaparecen. Un clic en un elemento gris de otra capa mientras se edita un valor o una variante solo lo elige allí (también un clic en él en *Estructura*: la fila se queda); la primera edición – un campo de sus propiedades, arrastrarlo o un doble clic – lo convierte en un cambio de ese valor o variante: entonces se mueve y edita como uno propio, y sus propiedades ofrecen *Quitar el cambio* y *Ocultar con IP55*. *Estructura* marca un elemento de la forma base que un valor cambia con el nombre del valor y uno que oculta con *oculto: IP55*. Un clic derecho en un cuerpo en la vista 3D abre el mismo menú que en *Estructura*; los menús del área de dibujo y de *Estructura* nombran el elemento y empiezan con los mismos botones (duplicar, eliminar, girar, reflejar, *Traer al frente* (Ctrl+Inicio) y *Enviar al fondo* (Ctrl+Fin) arriba o abajo del todo de la pila, *Subir* y *Bajar* un puesto). Un cuerpo que resta se dibuja muy transparente en rojo con aristas discontinuas en el área de dibujo. El resumen de las condiciones dice qué cambia un valor de un cuerpo (color, posición, tamaño). Una condición con dos valores de un mismo parámetro nunca se cumple: *Experto* lo dice y ofrece *Uno u otro* (a o b); la tarjeta de un valor que no dibuja, cambia ni oculta nada dice que aún no tiene efecto. El tamaño de una pieza se toma solo de la forma base.

**Reglas, otras vistas, problemas y marco de las ventanas.** En *Experto*, cada ajuste de un cuerpo, elemento o conexión tiene *cuando* a su derecha; un clic abre la ventana de sus reglas. En *Avanzado*, el mismo *cuando* abre la misma ventana para reglas de una sola condición (un valor de un parámetro); una regla que dice más solo se lee allí. La marca de las reglas de un ajuste es una casilla amarilla con su número, en las propiedades y en *Estructura*. Una regla dice: mientras se cumple su condición, el ajuste tiene su valor. Una condición se compone con clics o se escribe como texto (`&&`, `||`, `!`, paréntesis, `==`, `!=`, `<`, `<=`, `>`, `>=`, los nombres de los parámetros y variables como `count`, `width`, `height`, `depth` y `piece`). Abajo está el valor base (*si no*); de las reglas que se cumplen vale la más precisa (la que restringe más parámetros), de dos igual de precisas la de arriba, y el asa cambia el orden. Una regla que nunca se cumple, o que nunca surte efecto porque una más precisa siempre vale con ella, está marcada, y el *Resumen de las reglas* (*Ayuda › Reglas*) lista todas las reglas de la familia como tabla (una columna por valor de un parámetro, un valor fijado por una regla en su color; un clic en una línea lleva a su ajuste) con estas indicaciones. *Convertir las capas en reglas* convierte las capas de Avanzado en reglas; en Avanzado lo que solo Experto puede expresar es de solo lectura. Un punto de conexión del símbolo del plano (*Arranque de línea*) puede tener reglas como cualquier conexión, el punto cero de un dibujo como el punto cero del modelo. *Parámetros* tiene la lista *Valores mostrados* con un campo de búsqueda: elige los valores que muestran el área de dibujo y la vista previa y no cambia nada en la familia; *Otras vistas* lista solo las vistas que aún no se muestran. La pestaña *Problemas ({})* y las indicaciones sobre el área de dibujo dicen qué impide que una familia esté definida (reglas ilegibles, condiciones sin valor, una conexión fuera del modelo 3D) y qué es solo una indicación (un valor sin efecto). Todas las ventanas del editor tienen el mismo marco: cerrar con entradas aún no aplicadas pregunta *Aplicar*, *Descartar* o *Seguir editando* (Intro aplica, Esc sigue editando). En el dibujo, en 2D y en 3D, un *Paso (mm)* y la cuadrícula fijan cuánto mueven un clic o las teclas de flecha lo elegido (Mayús: diez pasos; los puntos de conexión se quedan en la cuadrícula de 4 mm), y *Ajustar a la cuadrícula* en el menú de la cuadrícula de un dibujo activa o desactiva el ajuste; la herramienta *Punto cero* (O) funciona igual en ambos. Comandos: `set_family_rule` (una regla en `body`, `connection`, `group`, `zero`, `line_stub` o un elemento de un dibujo, `which` `zero` su punto cero), `family_rules`, `check_family_expression`, `set_family_level` y `family_problems`, que lista lo que muestran el editor y la comprobación del proyecto; `make_family_rules` (*Convertir las capas en reglas*), `leave_out_family_drawing` (un dibujo o el modelo 3D omitido) y `take_builtin_family` (de vuelta a la familia integrada, o con `keep` conservar la versión propia). La marca de las reglas es un pequeño signo de bifurcación junto a cada campo (en Avanzado y Experto, en 2D y 3D): relleno con el número de sus reglas cuando el campo tiene alguna; un clic crea una regla para exactamente ese ajuste o muestra sus reglas; los ajustes sin campo propio se listan bajo *Depende de los parámetros*. Las propiedades de un elemento o de un cuerpo dicen bajo *Oculto en* en qué valores o variantes está oculto, cada uno con un enlace allí y *Volver a mostrar allí*; tal ocultación no aparece otra vez como condición. Los pasos de una condición en la ventana de las reglas se deshacen con Ctrl+Z y se rehacen con Ctrl+Y, después las reglas aplicadas, como cualquier otro cambio. Un elemento de otra capa elegido en 2D se marca en *Estructura*, que se desplaza hasta él. La leyenda está dentro del área de dibujo abajo a la izquierda, igual en 2D y 3D; un interruptor de la vista que no puede hacer nada allí no se muestra, y *Sustituir variables* también es un interruptor del área de dibujo donde un texto tiene variables, el mismo ajuste que en *Otras vistas*. Los tiradores de un texto girado giran con él; activar la herramienta *Punto cero* termina cualquier otra elección. Lo que se dibuja aquí y está oculto en otra variante o valor es naranja en el área de dibujo, igual en 2D y 3D, con una línea de la leyenda que lo activa como los demás colores; *Resultado* también lo desactiva. Las elecciones del editor son los campos del único conjunto: una elección de una lista, varios valores de una lista (sobre qué se monta un aparato), una condición escrita en varias líneas.

### El editor de familias en imágenes

![El editor de símbolos con la familia Toma de corriente en 3D: Estructura a la izquierda, el modelo en el centro, Parámetros a la derecha](../../images/symbol-editor-family.png)

1. La **cinta** tiene los grupos de la familia (guardar, importar, exportar), la vista de la
   familia (resumen, 2D, 3D), la edición y la ayuda; las pestañas *2D* y *3D* añaden las
   herramientas de la vista.
2. **Estructura** lista los cuerpos o los elementos de la vista, agrupados por su condición;
   **Propiedades** debajo muestra los ajustes de lo elegido.
3. El **área de dibujo** en el centro, con la ruta de la familia encima.
4. **Parámetros** muestra una tarjeta por valor con sus imágenes; un clic en una tarjeta
   edita ese valor.

![Un valor de la toma de corriente en edición: la capa sobre el modelo, un elemento oculto con el valor y el botón para mostrarlo de nuevo, la leyenda abajo](../../images/symbol-editor-value.png)

Mientras se edita un valor, los elementos nuevos y los cambios solo le pertenecen a él. La
leyenda abajo del área de dibujo nombra los colores: tomado, cambiado por el valor, repetido
por pieza y ocultado por el valor; un clic en un color lo apaga. La línea sobre el dibujo
dice lo que el valor oculta y ofrece *Mostrarlos de nuevo*, en 2D como en 3D. Un mensaje tras
borrar queda sobre la leyenda. *Ctrl+Z* en un campo deshace toda la edición del campo.

![La base portafusibles NEOZED D02 de la familia Fusible en 3D: base, collar, tapón roscado e indicador por polo](../../images/symbol-editor-fuse.png)

Cada familia incorporada tiene un modelo 3D de su propio dispositivo: el fusible es una base
portafusibles NEOZED D02 con un tapón roscado por polo, o una base NH NH00 a NH3 (base, dos
contactos, cartucho y empuñadura), el interruptor automático tiene su palanca, el interruptor
diferencial su botón de prueba. Un dispositivo de varios polos construye un polo y lo repite
según el número de polos que aporta su variante (*Número de polos*), como una toma de corriente
repite sus tomas. *Ayuda* en la
cinta, o el *?* de un panel, abre la ayuda del editor con una búsqueda en sus temas.

## Editor de símbolos y bibliotecas

Además de los símbolos IEC hay símbolos NFPA / JIC
(40: bobinas, bobinas de temporizador, contactos, contactos de cierre y de apertura
temporizados, contactos de sobrecarga, contactos principales, pulsadores, parada de
emergencia, selector, interruptores de pedal, de final de carrera, de flotador, de presión,
de temperatura, de caudal y de proximidad como NA y NC, interruptores automáticos,
seccionadores, fusibles, pilotos, bocinas, solenoides, transformadores de mando, motores,
resistencias en zigzag y condensadores con la placa curva), símbolos de técnica de fluidos
(ISO 1219: bombas, compresor, motor hidráulico, cilindros de simple y de doble efecto,
válvulas 3/2, 4/2 y 5/2, válvulas antirretorno, limitadoras, de bola y reguladoras de
caudal, regulador de presión, unidad de mantenimiento, filtro, acumulador, refrigerador,
manómetro, depósito, silenciador), símbolos unifilares / de vista general (referencias
cruzadas al dispositivo, no forman parte de la lista de redes) y cajas negras / cajas de
PLC. Los juegos nacionales para China (GB), Rusia y la CEI (GOST) y Japón (JIS) llevan
las letras de dispositivo de GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) y JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), de modo que los dispositivos colocados se numeran
`-KM1`, `-MCCB1`; se dibujan como los símbolos IEC, que GB/T 4728 y JIS C 0617 adoptan
(las proporciones ESKD de los dibujos GOST no se reproducen). El juego suizo (CH) dibuja
el borne, los bornes PE y N y la borna con cuatro puntos de conexión con un contorno
cuadrado en lugar del círculo; conservan la letra `X` y funcionan como los bornes IEC en
las regletas de bornes, la numeración y los informes. Los símbolos propios se
dibujan en el editor de símbolos (líneas, polilíneas, polígonos, arcos, semicírculos, rectángulos, círculos, textos, campos de
identificador / etiqueta, puntos de conexión en la rejilla de 4 mm, función como función
principal, contacto, borne, punto de PLC), o se copian de un símbolo integrado; se
guardan en el proyecto y se intercambian como archivos de biblioteca.

Un símbolo puede tener **entradas**: parámetros como el número de tomas o USB, cada uno con un
tipo (sí / no, número, texto), un valor predeterminado y los valores que admite. En el editor
de símbolos, los puntos de conexión y los gráficos reciben una condición sobre ellas (`usb`,
`outlets >= 2`): están presentes mientras se cumple, y una vista previa muestra cualquier
combinación. Las propiedades de un símbolo colocado muestran sus entradas como campos (comando
`set_symbol_inputs`). Un cambio conserva el identificador y los hilos; el que quitaría un punto
de conexión con un hilo se rechaza y nombra el hilo. El símbolo de instalación *Toma de
corriente, de 1 a 4 tomas* dibuja así de una a cuatro tomas, con y sin USB e IP44. La
comprobación *Entradas de símbolos* enumera las entradas sin valor.

La lista de normas del proyecto decide cómo se dibujan los símbolos que se entregan
(comando `set_standards`, también solo para los símbolos con `--kind symbol`): con `ch`
delante, cada borne se dibuja cuadrado; con `nfpa`, las bobinas, contactos, pulsadores,
interruptores, interruptores automáticos, fusibles, pilotos, válvulas, resistencias y
condensadores toman sus dibujos NFPA. Los símbolos colocados se quedan como están y sus puntos de conexión no se mueven.
Un símbolo que la lista no dibuja se dibuja como lo dibuja IEC, y la comprobación
*Elementos de normas más abajo en la lista* lo nombra; `pin_library_item --kind symbol`
mantiene un símbolo en otra norma. GB, GOST y JIS dibujan como IEC; sus letras de
dispositivo son los esquemas de códigos de letras GB/T 7159, GOST 2.710 y JIS C 0401. El centro de
inserción ya no ofrece las claves antiguas de los juegos nacionales y de los símbolos NFPA
con gemelo IEC (`gb_coil_km`, `ch_term`, `nfpa_no`): las páginas que los colocan se
dibujan como antes, y `adopt_standard_keys` los reescribe a las claves IEC y pone su
norma delante, siempre que el proyecto use un solo juego y nada se dibuje de otro modo.

Las **convenciones de EE. UU.** están desactivadas en un proyecto nuevo, que es métrico.
*Archivo › Nuevo › Nuevo proyecto desde plantilla* tiene la opción *EE. UU.: pulgadas,
símbolos NFPA y peldaños de escalera* (comando `adopt_us_conventions`): las longitudes,
coordenadas y cotas nuevas se dan en pulgadas (propiedad del proyecto *Unidades de
medida*), el montaje muestra pulgadas, los símbolos NFPA van antes de las demás normas y las páginas sin marco propio
toman el marco *Tabloid escalera (NFPA)* (11 x 17 in). Sus filas son peldaños numerados
según la página, bajando por la escalera izquierda y luego por la derecha: la página 20
tiene los peldaños 2001 a 2030 y 2031 a 2060, y las referencias cruzadas y los números
de dispositivos por posición indican el peldaño. En el editor de marcos, *Peldaños de
escalera* convierte cualquier marco en uno así, con el primer peldaño (0 o 1) y la
opción de que los números empiecen por la página. La banda de columnas y la banda de filas
tienen cada una su tamaño (*Bandas de columnas / filas*; `strip` y `row_strip` de
`set_frame`), de modo que los números de peldaño tienen sitio sin una banda de columnas alta.

**Una escalera en cualquier lugar de una página** se coloca con *Insertar › Texto › Peldaños
de escalera* y no necesita un marco de escalera. Es un texto que figura en cada uno de sus
peldaños, desde el punto en que se hace clic hacia abajo, y se selecciona, mueve, copia y
elimina como un todo. Sus propiedades dan el primer peldaño (un número cualquiera, así que
una segunda escalera puede continuar la primera), el número de peldaños, la distancia entre
ellos y si los números empiezan por la página; `{rung}` en el texto es el número. Las
referencias cruzadas y los números de dispositivos por posición nombran un símbolo por el
peldaño a su izquierda: de las escaleras a su izquierda cuenta la más cercana que tiene un
peldaño a su altura, y cada peldaño llega hasta la mitad de la distancia al siguiente. Al
lado, por encima y por debajo de todas las escaleras el marco da el lugar como antes. Con
escaleras de 10 peldaños separados 20 mm en el borde izquierdo (desde 1) y en el centro
(desde 11) de la página 20, una bobina a la derecha de la escalera central en su tercer
peldaño es `/2013`. Una escalera no es un dispositivo: no tiene identificador ni figura en
ninguna lista de dispositivos. Línea de comandos / MCP: `add_text` y `update_text` con `rungs`
(cuántos; 0 lo convierte en un texto corriente), `rung_distance`, `first_rung` y
`rungs_after_page`.

**Editar símbolo** en el menú contextual de un símbolo colocado o, para el seleccionado,
en *Datos maestros › Símbolos* abre el editor de
símbolos en su definición; un cambio en él vale para cada colocación del símbolo en el
proyecto.
Un símbolo integrado se cambia en una copia: **Copiar el símbolo al proyecto y editarlo** en el menú contextual lo copia en los
símbolos del proyecto, dibuja los símbolos seleccionados con la copia y la abre en el editor de símbolos
(`copy_symbol_to_project`); conservan la definición de función del símbolo integrado, de modo que las comprobaciones, los informes y
la simulación los tratan como antes. Para todas las colocaciones a la vez, el editor de símbolos lista los símbolos integrados
que usan las páginas: **Copiar en el proyecto y editar las N colocaciones** las dibuja todas con una sola copia, en un solo paso
de deshacer (`copy_symbol_for_all`); las colocaciones en páginas liberadas, en páginas que tiene otro usuario y en páginas que retiene una sección de trabajo se quedan como
están; el editor dice antes cuántas retiene una sección.
**Importar… › Dibujo o imagen (DXF, DWG, SVG, PNG, JPEG)…** importa un dibujo (DXF, DWG, SVG) o una imagen (PNG, JPEG): un diálogo pregunta por su
tamaño (escala, ancho o alto; las proporciones se conservan) y si se convierte en un símbolo nuevo, con el nombre del
archivo, o se añade al abierto. Una imagen se convierte en una imagen, de 40 mm de ancho si no se cambia, un dibujo
en sus líneas, formas y textos; la esquina superior
izquierda es el punto de inserción, y los puntos de conexión se colocan después encima.
El comando `create_symbol_from_image` hace lo mismo (salvo para DWG) con un tamaño propio y puntos de
conexión con nombre (`pins` como `VIN:0,8;GND:40,8`, en mm desde la esquina superior
izquierda, y hacia abajo, en la rejilla de 4 mm, cada uno con un nombre y un punto
propios); su respuesta indica lo que aún le falta al símbolo. Las formas de un
dibujo conservan sus colores, anchos y tipos de línea. Un archivo de imagen puede ocupar hasta 4 MiB.
**DXF:** *Exportar… › El símbolo seleccionado como dibujo DXF* escribe el símbolo entero
para otros programas CAD: líneas, contornos, círculos, rellenos y textos con sus colores y anchos
de línea, un texto dinámico y cada fila de un bloque de atributos como un texto del tipo `<LABEL>`,
los puntos de conexión como bloques `OEC_PIN` con campos y los puentes como líneas de la capa
`OEC_BRIDGE`; lo que ningún objeto de un dibujo contiene, como las condiciones, se guarda en campos
ocultos. En un símbolo con imágenes PNG o JPEG, un diálogo pregunta si se escriben como archivos
junto al dibujo o si el dibujo es un solo archivo con marcadores de posición. El diálogo ofrece
también los **puntos de la cuadrícula** alrededor del símbolo, para alinear puntos de conexión en el
programa CAD: están en la capa bloqueada `OEC_GRID` y nunca se vuelven a leer.
*Importar…* vuelve a leer un dibujo así, también tras cambiarlo en un programa CAD, y el
dibujo de cualquier otro programa como gráfico de un símbolo nuevo; si el símbolo abierto
tiene objetos, el editor pregunta si se añade a él. Un dibujo puede tener hasta 20 MB y
50.000 objetos.
**SVG:** *Exportar… › El símbolo seleccionado como dibujo SVG* escribe el símbolo para programas de dibujo
y páginas web, con sus imágenes en el archivo. *Importar… › Dibujo o imagen (DXF, DWG, SVG, PNG, JPEG)…* vuelve a leer ese dibujo como símbolo
entero, con sus puntos de conexión y ajustes, también si otro programa lo ha cambiado. Los textos junto a un punto de
conexión son su designación y sus campos; al cambiarlos cambia el punto de conexión: `DESIGNATION_SIDE` (`auto`,
`left`, `right`, `above`, `below`), `CONTACT_DIRECTION` (`all` o algunos de `up right down left`), `INTERNAL` (`yes`,
`no`), `FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`, `suction`, `leakage`,
`measuring`, `passage`) y `WHEN` (su condición). Un grupo copiado es un punto de conexión nuevo.
Inkscape muestra las capas *Graphics*, *Bridges* y *Connection points*; una línea en *Bridges* de un punto de conexión
a otro es un puente. Con *Puntos de la cuadrícula* la exportación añade la cuadrícula en una capa bloqueada, que no se importa.
De otros dibujos, los degradados llegan
como contornos; la transparencia, los filtros y las máscaras no se leen.
Un elemento seleccionado muestra **tiradores** como las formas de una página: las
esquinas y los puntos medios de los bordes de los rectángulos, las esquinas de las
imágenes (se conserva la relación de aspecto), los extremos y vértices de líneas y
polilíneas, los extremos y el centro de un arco, cuatro puntos de un círculo para su radio. Su **tirador de giro** redondo lo
gira en pasos de 15° (1° manteniendo Alt): los gráficos y las imágenes alrededor de su
centro, los textos, campos y bloques de atributos alrededor de su posición. El ancho y el
alto de rectángulos e imágenes y la longitud de las líneas se escriben en sus
propiedades.
Un rectángulo, un polígono o un círculo tiene un **trazo** y un **relleno**, cada uno con su color; el
trazo tiene un ancho de línea, puede ser discontinuo y, en una forma rellena, omitirse. Mientras hay una
herramienta de dibujo elegida, las propiedades son las de lo que dibuja a continuación; con varios
elementos seleccionados muestran lo que todos tienen, y un cambio se aplica a todos.
El menú contextual de la selección cambia su lugar en el orden de dibujo (**Orden**) y la alinea
(**Alinear**, **Distribuir**); mientras no hay nada seleccionado, el panel muestra las propiedades del propio símbolo.
Una **imagen del artículo** (herramienta *Imagen del artículo*, dos esquinas de su área)
reserva el sitio de la foto de producto de un artículo del equipo, como un campo el de un
texto: la imagen de su artículo principal, del artículo en una posición de su lista de
artículos o del artículo de la función. La imagen llena tanto del área como permite su
relación de aspecto, centrada y derecha, de modo que un solo símbolo muestra cualquier
artículo en una página de vista general, de red o de bus; un artículo sin imagen muestra
la imagen de sustitución elegida, o nada. Se dibuja en la página y en las exportaciones
PDF y SVG (una exportación DXF contiene su marco) y sigue al instante una nueva imagen
del artículo.
Un símbolo colocado de la biblioteca (uno propio o un símbolo de EPLAN importado) se
puede dibujar más grande o más pequeño: **Escala** en sus propiedades (o `update_symbol`
con `scale`, de 0,1 a 10) escala sus gráficos y sus puntos de conexión, mientras que sus
textos conservan su tamaño, para que los símbolos importados encajen en el dibujo; los
hilos de sus puntos de conexión siguen.
Un símbolo colocado se puede **sustituir** por otro símbolo de la biblioteca:
**Reemplazar símbolo…** en el menú contextual de los símbolos seleccionados, o el botón
junto al nombre en sus propiedades, abre un selector con una vista previa de cada símbolo
que encaja, primero los de la misma categoría y, salvo que se desactive, los que tienen
tantos puntos de conexión y son de la misma categoría de función (contactos para un
contacto); los símbolos con más puntos de conexión y los retirados no se ofrecen; una búsqueda con `*` y `?` lo acota, un doble clic o Intro
reemplaza, todos los símbolos seleccionados en un solo paso de deshacer
(`update_symbol` con `symbol`, `list_symbol_replacements` enumera los símbolos que
encajan). Su identificador del equipo, su designación (dirección de PLC, número de borne), su texto
de función, las designaciones de sus puntos de conexión, las propiedades colocadas y los
artículos se mantienen, y los hilos de sus puntos de conexión siguen a los del nuevo
símbolo en su orden. Un símbolo de la biblioteca toma la escala del anterior, salvo que
su clave indique otra (`user:x@0.5`). Los puntos de conexión que el nuevo símbolo no
tiene dejan sus hilos abiertos; una definición de función que no encaja con el nuevo
símbolo se elimina. Los potenciales, puntos de interrupción, nodos de conexión y
gráficos solo se intercambian con símbolos de su propio tipo, ya que su designación
nombra la red; las cajas de dispositivo y los símbolos cuyo propio símbolo de biblioteca
falta no se intercambian.
Un símbolo que ya no se debe usar se **retira**: **Retirado: ya no se ofrece para nuevas colocaciones** en sus propiedades
en el editor de símbolos (comando `retire_symbol_definition`, con `retired` en false para volver a ofrecerlo). El centro de
inserción, sus favoritos y Reemplazar símbolo lo omiten, también cuando se busca su nombre exacto; el editor de símbolos lo
sigue mostrando. Las páginas que lo contienen quedan como están y se copian y pegan; un comando que nombra su clave lo
coloca, igual que los artículos y macros que lo usan. `list_symbols` lo nombra solo al buscar su clave o nombre exacto, con
`retired`. Un símbolo retirado en la biblioteca maestra queda retirado en el proyecto con la siguiente sincronización; una
copia de él (*Duplicar*) no.
**Eliminar** en el editor de símbolos quita un símbolo que no está colocado (comando `delete_symbol_definition`). Si hay
artículos del proyecto que lo nombran, en una función, como símbolo propio o en planos de instalación, el editor los lista
antes y pregunta; el comando los lista en su respuesta (`parts`). Los artículos conservan la clave y lo sustituye el símbolo
integrado del tipo. Un nombre nuevo (`rename_symbol_definition`) no cambia nada en los artículos, que nombran el símbolo por
su clave.
**Reemplazar los N símbolos de este tipo** en ese selector reemplaza todas las
colocaciones de ese tipo de símbolo en el proyecto (se ignora el factor de escala),
cada una conserva su escala, en un solo paso de deshacer (`replace_symbol_for_all`); las colocaciones en páginas
liberadas, en páginas bloqueadas por otros usuarios y en páginas que retiene una sección de trabajo permanecen como estaban; el
selector dice antes cuántas retiene una sección.
Sin seleccionar nada en las páginas, el panel **Reemplazar símbolos en bloque** (cinta
**Datos maestros**, grupo **Símbolos**, o **Ver › Paneles**) enumera cada símbolo colocado
en el proyecto con el número de sus colocaciones (`list_symbol_types`). Al elegir uno se
enumeran sus colocaciones por página con sus identificaciones y textos de función, todas
marcadas: **Ninguno**, **Todos**, **Solo la página actual** y la casilla de una página lo
cambian, **Mostrar** lleva a una colocación. Los símbolos que se ajustan a todas se ofrecen
como en el selector, y **Reemplazar N símbolos** dibuja las colocaciones marcadas con el
elegido en un solo paso de deshacer; las colocaciones en páginas liberadas y generadas y en
páginas bloqueadas por otros usuarios se cuentan y permanecen como estaban.
**Colocar en otra representación** (menú contextual de un símbolo seleccionado de un
equipo, o la cinta junto a **Reemplazar símbolo…**) dibuja su función una vez más: el
siguiente clic en una página coloca el símbolo unifilar de uno multifilar (o al revés), en
una página de vista general el propio símbolo de la función. El nuevo símbolo muestra los
datos de la función (`place_function`); un rechazo (un tipo ya dibujado, una página que no
lo admite) se muestra.
El valor de una fila de un bloque de atributos puede calcularse: una **propiedad de
bloque** del proyecto tiene un formato. **Formato…** (en la fila del bloque de atributos,
en la **Base de propiedades** o en la cinta) lo edita como texto o, en la pestaña
**Elementos**, como lista de sus partes y variables: cada fila tiene su campo, un selector
de propiedad para una propiedad y botones para moverla o eliminarla; **Añadir propiedad**
añade una propiedad como parte nueva, y **Añadir** ofrece textos, funciones,
condiciones, un **Texto separador** (en un join) y variables. Los errores y los pasos
estimados se muestran con cada cambio; un guardado es un solo paso de deshacer.

Un formato también puede definir una **lista**, por ejemplo los puntos de E/S de una tarjeta o los puntos de conexión de
un aparato: empieza por `each point in connection_points`, y cada línea siguiente es una parte de una entrada
(`name: point.name`). Cada entrada tiene entonces sus propios textos (`user.points[2].name`). La cuadrícula de propiedades
muestra la lista en una línea que se abre a sus entradas, y **Colocar todo** en **Colocación de propiedades** pone todos
los textos en filas junto al símbolo. La pestaña **Galería** de la **Base de propiedades** tiene formatos prediseñados,
como una tabla de E/S de PLC, una lista de E/S de PLC o el cableado de un aparato, con una vista previa; uno forma parte
del proyecto solo después de **Añadir al proyecto**.

La pestaña **Definiciones de propiedades** cuenta dónde se usa cada propiedad de usuario y filtra la lista por usadas,
sin usar u obsoletas. **Buscar dónde se usa** lista los objetos con un valor y los formatos, elementos de biblioteca,
ajustes y revisiones que nombran la propiedad; **Mostrar** va a un objeto en su página. **Eliminar los no usados**
elimina exactamente las propiedades que nada usa, en un solo paso de deshacer; una en uso no se puede eliminar. Una
propiedad marcada como **Obsoleta** conserva y muestra sus valores, pero ya no se ofrece para un uso nuevo.

El texto de función contiene solo lo que se ha escrito. **Texto de función automático** muestra ese texto y, donde no se ha
escrito ninguno, lo que da un formato; sin formato es el texto de función de ruta de la columna. **Formato del texto de
función automático** se fija para el proyecto, en una definición de función o para una sola función. Con
`connection_points.signal_target` sigue la señal a través de bornes, conectores y puntos de interrupción, también a otras
páginas, hasta el primer aparato que la interrumpe: una entrada de PLC muestra entonces el texto de su sensor.
`enter_automatic_function_texts` introduce los textos donde no hay ninguno, para que se mantengan cuando cambia el
circuito.

El editor de símbolos muestra también las entradas de una lista: elija una para una fila de un bloque de atributos, y
**Repetir** copia los textos, marcos y líneas seleccionados para las entradas siguientes, como más abajo para los puntos
de E/S. **Posición como referencia cruzada** es la ubicación de una función tan corta como una referencia cruzada en la
página que la muestra (`/4.2`).

El símbolo de una tarjeta de PLC o su vista general puede mostrar los puntos de E/S del dispositivo: **Dirección del
punto de E/S [n]**, **Descripción del punto de E/S [n]** y **Ubicación del punto de E/S [n]** son la dirección, el
texto de función y la referencia cruzada del punto n, ordenados por dirección. Siguen a los puntos, donde se cambian
los valores; un número para el que la tarjeta no tiene punto no muestra nada. Un símbolo con todos los canales de una
tarjeta muestra en su lugar la dirección y el comentario de su canal n, sin ubicación. La ubicación es un enlace al
punto: Ctrl + clic en el editor, un clic en el PDF. **Añadir los textos de un punto de E/S** (menú contextual del
editor de símbolos) coloca los tres textos del punto siguiente. Con ellos seleccionados, **Repetir** en **Puntos de
E/S** copia la selección, también marcos y líneas, para el número de puntos y a la distancia indicados.

## Contribuir un símbolo

Los símbolos incluidos son archivos de biblioteca del código fuente, un archivo JSON por símbolo en la carpeta de su
norma: `crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` o `general`). En ejecución solo se leen;
un proyecto cambia una copia de ellos. Un nuevo símbolo incluido es uno de esos archivos, su número de artículo y las
traducciones de su nombre; no necesita ningún cambio en el código Rust:

1. Dibujar el símbolo en el editor de símbolos de un proyecto y comprobarlo allí (puntos de conexión en la rejilla,
   función, letra de identificación).
2. **Exportar como símbolo incluido…** bajo sus propiedades: elegir la norma, la clave (por defecto: la clave sin
   `user:`), la categoría del centro de inserción y, para un dispositivo, la plantilla de función (por defecto: la del
   símbolo integrado que copia), y luego **Exportar…**. El archivo es el que una carpeta de proyecto escribe para el
   símbolo con esa clave, sin su biblioteca ni su clave de orden.
3. Poner el archivo en la carpeta de su norma. El archivo de orden `symbol.order.json` de al lado puede quedar como
   está: un símbolo que no nombra va después de los nombrados.
4. `cargo run -p openecraft-model --example number_items` da al símbolo su número de artículo fijo, una línea añadida
   a `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Añadir el nombre del símbolo con su traducción alemana, francesa y española a un archivo de catálogo
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) y ejecutar `cargo run -p openecraft-i18n --example tidy`.
6. Abrir una pull request con estos cambios; `cargo test` comprueba el archivo (canónico, nombrado por su clave, en la
   carpeta de su norma), su número y su nombre.

La línea de comandos hace lo mismo:

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

Una clave que un símbolo incluido tiene en otras normas da otro dibujo de él en la norma elegida, como lo son los
bornes suizos cuadrados de `ch`: conserva los puntos de conexión de la clave (las mismas designaciones en los mismos
lugares), su plantilla de función y su clase, para que un proyecto que cambia de norma conserve sus conexiones, y
conserva el número de artículo de la clave. Se rechazan una clave que la norma elegida ya dibuja, en `general` una
clave que dibuja otra norma (General contiene los símbolos que ninguna otra norma dibuja), una clave antigua de un
conjunto nacional o de NFPA, un símbolo con problemas que muestra el editor, la categoría *Símbolos de usuario* y un
símbolo de dispositivo sin plantilla de función.

Los archivos son la única fuente de los símbolos incluidos: un símbolo incluido se cambia en su archivo, y desde allí
se comprueba su nombre con el catálogo y las fuentes. Las claves antiguas de los conjuntos nacionales y de NFPA
(`gb_coil_km`, `ch_term`, `nfpa_no`) figuran en `symbol.aliases.json`, junto a la carpeta de la norma cuyo dibujo
nombran.
