# Pruebas de rendimiento E5 — 9 funcionalidades (5 repeticiones)

- Fecha de ejecución: 2026-11-16T02:41:52.218Z
- Entorno: medición de orquestación/controlador con dependencias simuladas (mocks), sin IPC Tauri real, sin red real, sin escritura en disco.
- Repeticiones por caso: 5

## Resumen general

| # | Funcionalidad | Caso(s) | Mediana(s) ms |
|---|---|---|---:|
| F1 | Abrir aplicaciones | Abrir aplicaciones | 0.034 |
| F2 | Buscar información en internet | Buscar información en internet | 0.033 |
| F3 | Crear archivos y carpetas | Crear carpeta; Crear archivo | 0.035 / 0.03 |
| F4 | Buscar archivos y carpetas | Buscar archivo; Buscar carpeta | 0.035 / 0.04 |
| F5 | Consultar información básica del sistema | Consultar información básica del sistema | 0.036 |
| F6 | Mover carpetas y archivos | Mover carpetas y archivos | 0.027 |
| F7 | Consultar el historial de las acciones | Consultar el historial de las acciones | 0.044 |
| F8 | Detener y cancelar tareas | Detener y cancelar tareas | 93.13 |
| F9 | Estado del asistente | Estado del asistente | 0.003 |

---

## F1. Abrir aplicaciones

**Descripción:** Apertura de una aplicación autorizada vía IPC nativo + lista blanca.

### Abrir aplicaciones

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 1.118 |
| 2 | 0.047 |
| 3 | 0.034 |
| 4 | 0.02 |
| 5 | 0.02 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.034 |
| Promedio | 0.248 |
| Mínimo | 0.02 |
| Máximo | 1.118 |
| Rango (máx-mín) | 1.098 |
| Desv. estándar | 0.435 |

---

## F2. Buscar información en internet

**Descripción:** Búsqueda web (web_search en Rust) + síntesis con modelo de chat.

**Nota:** Medición de orquestación con intent simulado (sin red real).

### Buscar información en internet

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 0.975 |
| 2 | 0.046 |
| 3 | 0.033 |
| 4 | 0.018 |
| 5 | 0.019 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.033 |
| Promedio | 0.218 |
| Mínimo | 0.018 |
| Máximo | 0.975 |
| Rango (máx-mín) | 0.957 |
| Desv. estándar | 0.379 |

---

## F3. Crear archivos y carpetas

**Descripción:** Preparación de operación de escritura y solicitud de confirmación (no escribe en disco).

### Crear carpeta

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 0.939 |
| 2 | 0.052 |
| 3 | 0.035 |
| 4 | 0.015 |
| 5 | 0.019 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.035 |
| Promedio | 0.212 |
| Mínimo | 0.015 |
| Máximo | 0.939 |
| Rango (máx-mín) | 0.924 |
| Desv. estándar | 0.364 |

### Crear archivo

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 1.081 |
| 2 | 0.041 |
| 3 | 0.03 |
| 4 | 0.016 |
| 5 | 0.019 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.03 |
| Promedio | 0.237 |
| Mínimo | 0.016 |
| Máximo | 1.081 |
| Rango (máx-mín) | 1.065 |
| Desv. estándar | 0.422 |

---

## F4. Buscar archivos y carpetas

**Descripción:** Búsqueda BFS en raíces autorizadas, con filtro y orden de resultados.

### Buscar archivo

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 1.471 |
| 2 | 0.061 |
| 3 | 0.035 |
| 4 | 0.022 |
| 5 | 0.024 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.035 |
| Promedio | 0.323 |
| Mínimo | 0.022 |
| Máximo | 1.471 |
| Rango (máx-mín) | 1.449 |
| Desv. estándar | 0.574 |

### Buscar carpeta

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 1.349 |
| 2 | 0.083 |
| 3 | 0.04 |
| 4 | 0.023 |
| 5 | 0.025 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.04 |
| Promedio | 0.304 |
| Mínimo | 0.023 |
| Máximo | 1.349 |
| Rango (máx-mín) | 1.326 |
| Desv. estándar | 0.523 |

---

## F5. Consultar información básica del sistema

**Descripción:** Lectura de hardware/OS/discos en backend y formateo de reporte.

### Consultar información básica del sistema

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 1.342 |
| 2 | 0.139 |
| 3 | 0.036 |
| 4 | 0.022 |
| 5 | 0.024 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.036 |
| Promedio | 0.313 |
| Mínimo | 0.022 |
| Máximo | 1.342 |
| Rango (máx-mín) | 1.32 |
| Desv. estándar | 0.517 |

---

## F6. Mover carpetas y archivos

**Descripción:** Preparación de movimiento con confirmación explícita (no modifica disco).

### Mover carpetas y archivos

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 1.069 |
| 2 | 0.037 |
| 3 | 0.027 |
| 4 | 0.014 |
| 5 | 0.018 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.027 |
| Promedio | 0.233 |
| Mínimo | 0.014 |
| Máximo | 1.069 |
| Rango (máx-mín) | 1.055 |
| Desv. estándar | 0.418 |

---

## F7. Consultar el historial de las acciones

**Descripción:** Lectura y formateo del historial/auditoría.

### Consultar el historial de las acciones

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 1.543 |
| 2 | 0.066 |
| 3 | 0.044 |
| 4 | 0.026 |
| 5 | 0.026 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.044 |
| Promedio | 0.341 |
| Mínimo | 0.026 |
| Máximo | 1.543 |
| Rango (máx-mín) | 1.517 |
| Desv. estándar | 0.601 |

---

## F8. Detener y cancelar tareas

**Descripción:** Cancelación de una tarea en vuelo (invalidación + checkpoints).

### Detener y cancelar tareas

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 86.963 |
| 2 | 93.445 |
| 3 | 93.13 |
| 4 | 93.028 |
| 5 | 95.189 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 93.13 |
| Promedio | 92.351 |
| Mínimo | 86.963 |
| Máximo | 95.189 |
| Rango (máx-mín) | 8.226 |
| Desv. estándar | 2.805 |

---

## F9. Estado del asistente

**Descripción:** Consulta/transición del estado observable del asistente/controlador.

### Estado del asistente

| Repetición | Tiempo (ms) |
|---:|---:|
| 1 | 0.068 |
| 2 | 0.004 |
| 3 | 0.003 |
| 4 | 0.002 |
| 5 | 0.002 |

| Métrica | Valor (ms) |
|---|---:|
| Mediana (p50) | 0.003 |
| Promedio | 0.016 |
| Mínimo | 0.002 |
| Máximo | 0.068 |
| Rango (máx-mín) | 0.066 |
| Desv. estándar | 0.026 |

---


**Archivos:** `C:\Users\TRABAJO\Downloads\ASTER TIC\docs\perf\raw\e5-benchmark-9.json`, `C:\Users\TRABAJO\Downloads\ASTER TIC\docs\perf\raw\e5-benchmark-9.md`
