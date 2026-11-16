# Pruebas de rendimiento E5 — 9 funcionalidades

- **Fecha de ejecución:** 2026-11-16T02:48:03.333Z
- **Repeticiones por caso:** 5
- **Entorno:** orquestación/controlador con dependencias simuladas (mocks), sin IPC Tauri real, sin red real, sin escritura en disco.

## Resumen general

| # | Funcionalidad | Caso | Mínimo (ms) | Máximo (ms) | Mediana (ms) |
|:--|:--------------|:-----|------------:|------------:|-------------:|
| F1 | Abrir aplicaciones | Abrir aplicaciones | 0.02 | 1.146 | 0.036 |
| F2 | Buscar información en internet | Buscar información en internet | 0.019 | 0.997 | 0.034 |
| F3 | Crear archivos y carpetas | Crear carpeta | 0.014 | 1.129 | 0.027 |
| F3 | Crear archivos y carpetas | Crear archivo | 0.013 | 0.985 | 0.026 |
| F4 | Buscar archivos y carpetas | Buscar archivo | 0.021 | 1.107 | 0.034 |
| F4 | Buscar archivos y carpetas | Buscar carpeta | 0.022 | 1.233 | 0.034 |
| F5 | Consultar información básica del sistema | Consultar información básica del sistema | 0.026 | 1.213 | 0.045 |
| F6 | Mover carpetas y archivos | Mover carpetas y archivos | 0.015 | 1.356 | 0.037 |
| F7 | Consultar el historial de las acciones | Consultar el historial de las acciones | 0.025 | 1.289 | 0.041 |
| F8 | Detener y cancelar tareas | Detener y cancelar tareas | 91.3 | 94.426 | 93.781 |
| F9 | Estado del asistente | Estado del asistente | 0.001 | 0.028 | 0.001 |

---

## Detalle por funcionalidad

## F1. Abrir aplicaciones

**Descripción:** Apertura de una aplicación autorizada vía IPC nativo + lista blanca.

### Caso: Abrir aplicaciones

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 1.146 |
| 2 | 0.046 |
| 3 | 0.036 |
| 4 | 0.02 |
| 5 | 0.024 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.02** |
| **Tiempo máximo**  | **1.146** |
| Mediana (p50)      | 0.036 |
| Promedio           | 0.254 |
| Rango (máx − mín)  | 1.126 |
| Desv. estándar     | 0.446 |

---

## F2. Buscar información en internet

**Descripción:** Búsqueda web (web_search en Rust) + síntesis con modelo de chat.

> **Nota:** Medición de orquestación con intent simulado (sin red real).

### Caso: Buscar información en internet

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 0.997 |
| 2 | 0.042 |
| 3 | 0.034 |
| 4 | 0.019 |
| 5 | 0.019 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.019** |
| **Tiempo máximo**  | **0.997** |
| Mediana (p50)      | 0.034 |
| Promedio           | 0.222 |
| Rango (máx − mín)  | 0.978 |
| Desv. estándar     | 0.388 |

---

## F3. Crear archivos y carpetas

**Descripción:** Preparación de operación de escritura y solicitud de confirmación (no escribe en disco).

### Caso: Crear carpeta

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 1.129 |
| 2 | 0.038 |
| 3 | 0.027 |
| 4 | 0.014 |
| 5 | 0.017 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.014** |
| **Tiempo máximo**  | **1.129** |
| Mediana (p50)      | 0.027 |
| Promedio           | 0.245 |
| Rango (máx − mín)  | 1.115 |
| Desv. estándar     | 0.442 |

### Caso: Crear archivo

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 0.985 |
| 2 | 0.036 |
| 3 | 0.026 |
| 4 | 0.013 |
| 5 | 0.019 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.013** |
| **Tiempo máximo**  | **0.985** |
| Mediana (p50)      | 0.026 |
| Promedio           | 0.216 |
| Rango (máx − mín)  | 0.972 |
| Desv. estándar     | 0.385 |

---

## F4. Buscar archivos y carpetas

**Descripción:** Búsqueda BFS en raíces autorizadas, con filtro y orden de resultados.

### Caso: Buscar archivo

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 1.107 |
| 2 | 0.06 |
| 3 | 0.034 |
| 4 | 0.021 |
| 5 | 0.024 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.021** |
| **Tiempo máximo**  | **1.107** |
| Mediana (p50)      | 0.034 |
| Promedio           | 0.249 |
| Rango (máx − mín)  | 1.086 |
| Desv. estándar     | 0.429 |

### Caso: Buscar carpeta

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 1.233 |
| 2 | 0.057 |
| 3 | 0.034 |
| 4 | 0.022 |
| 5 | 0.024 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.022** |
| **Tiempo máximo**  | **1.233** |
| Mediana (p50)      | 0.034 |
| Promedio           | 0.274 |
| Rango (máx − mín)  | 1.211 |
| Desv. estándar     | 0.48 |

---

## F5. Consultar información básica del sistema

**Descripción:** Lectura de hardware/OS/discos en backend y formateo de reporte.

### Caso: Consultar información básica del sistema

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 1.213 |
| 2 | 0.142 |
| 3 | 0.045 |
| 4 | 0.026 |
| 5 | 0.027 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.026** |
| **Tiempo máximo**  | **1.213** |
| Mediana (p50)      | 0.045 |
| Promedio           | 0.291 |
| Rango (máx − mín)  | 1.187 |
| Desv. estándar     | 0.463 |

---

## F6. Mover carpetas y archivos

**Descripción:** Preparación de movimiento con confirmación explícita (no modifica disco).

### Caso: Mover carpetas y archivos

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 1.356 |
| 2 | 0.053 |
| 3 | 0.037 |
| 4 | 0.015 |
| 5 | 0.02 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.015** |
| **Tiempo máximo**  | **1.356** |
| Mediana (p50)      | 0.037 |
| Promedio           | 0.296 |
| Rango (máx − mín)  | 1.341 |
| Desv. estándar     | 0.53 |

---

## F7. Consultar el historial de las acciones

**Descripción:** Lectura y formateo del historial/auditoría.

### Caso: Consultar el historial de las acciones

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 1.289 |
| 2 | 0.06 |
| 3 | 0.041 |
| 4 | 0.037 |
| 5 | 0.025 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.025** |
| **Tiempo máximo**  | **1.289** |
| Mediana (p50)      | 0.041 |
| Promedio           | 0.29 |
| Rango (máx − mín)  | 1.264 |
| Desv. estándar     | 0.499 |

---

## F8. Detener y cancelar tareas

**Descripción:** Cancelación de una tarea en vuelo (invalidación + checkpoints).

### Caso: Detener y cancelar tareas

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 91.3 |
| 2 | 94.426 |
| 3 | 93.377 |
| 4 | 93.781 |
| 5 | 94.226 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **91.3** |
| **Tiempo máximo**  | **94.426** |
| Mediana (p50)      | 93.781 |
| Promedio           | 93.422 |
| Rango (máx − mín)  | 3.126 |
| Desv. estándar     | 1.121 |

---

## F9. Estado del asistente

**Descripción:** Consulta/transición del estado observable del asistente/controlador.

### Caso: Estado del asistente

#### Tiempos por repetición

| Repetición | Tiempo (ms) |
|:----------:|------------:|
| 1 | 0.028 |
| 2 | 0.002 |
| 3 | 0.001 |
| 4 | 0.001 |
| 5 | 0.001 |

#### Estadísticas

| Métrica | Valor (ms) |
|:-------------------|-----------:|
| **Tiempo mínimo**  | **0.001** |
| **Tiempo máximo**  | **0.028** |
| Mediana (p50)      | 0.001 |
| Promedio           | 0.007 |
| Rango (máx − mín)  | 0.027 |
| Desv. estándar     | 0.011 |

---

**Archivos generados:**
- `C:\Users\TRABAJO\Downloads\ASTER TIC\docs\perf\raw\e5-benchmark-9.json`
- `C:\Users\TRABAJO\Downloads\ASTER TIC\docs\perf\raw\e5-benchmark-9-tablas.md`
