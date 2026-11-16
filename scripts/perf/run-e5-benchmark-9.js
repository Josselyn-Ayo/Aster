/**
 * Benchmark E5 - 9 funcionalidades (5 repeticiones cada una), tablas individuales.
 * Ejecutar: node scripts/perf/run-e5-benchmark-9.js
 */
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const SRC_DIR = path.resolve("src/controllers");
const OUT_JSON = path.resolve("docs/perf/raw/e5-benchmark-9.json");
const OUT_MD = path.resolve("docs/perf/raw/e5-benchmark-9-tablas.md");

const funcionalidades = [
  {
    id: "F1",
    nombre: "Abrir aplicaciones",
    descripcion: "Apertura de una aplicación autorizada vía IPC nativo + lista blanca.",
    caso: 'Abre la calculadora',
    tipo: "text",
    intent: { type: "open_authorized_app", app: "Calculadora" },
  },
  {
    id: "F2",
    nombre: "Buscar información en internet",
    descripcion: "Búsqueda web (web_search en Rust) + síntesis con modelo de chat.",
    caso: 'Busca el precio del dólar en internet',
    tipo: "text",
    intent: { type: "conversation" }, // fallback simulado; en real sería web_search
    nota: "Medición de orquestación con intent simulado (sin red real).",
  },
  {
    id: "F3",
    nombre: "Crear archivos y carpetas",
    descripcion: "Preparación de operación de escritura y solicitud de confirmación (no escribe en disco).",
    casos: [
      { label: "Crear carpeta", texto: "Crea una carpeta llamada Pruebas en Documentos", intent: { type: "create_folder", path: "C:\\Users\\test\\Documents\\Pruebas" } },
      { label: "Crear archivo", texto: "Crea un archivo notas.txt en Documentos", intent: { type: "create_file", path: "C:\\Users\\test\\Documents\\notas.txt" } },
    ],
    tipo: "multi-text",
  },
  {
    id: "F4",
    nombre: "Buscar archivos y carpetas",
    descripcion: "Búsqueda BFS en raíces autorizadas, con filtro y orden de resultados.",
    casos: [
      { label: "Buscar archivo", texto: "Busca tesis.pdf en documentos", intent: { type: "find_files", query: "tesis.pdf", scope: "documents", foldersOnly: false } },
      { label: "Buscar carpeta", texto: "Busca la carpeta Andi", intent: { type: "find_files", query: "Andi", foldersOnly: true } },
    ],
    tipo: "multi-text",
  },
  {
    id: "F5",
    nombre: "Consultar información básica del sistema",
    descripcion: "Lectura de hardware/OS/discos en backend y formateo de reporte.",
    caso: "Dame un resumen del sistema",
    tipo: "text",
    intent: { type: "system_info", topic: "resumen" },
  },
  {
    id: "F6",
    nombre: "Mover carpetas y archivos",
    descripcion: "Preparación de movimiento con confirmación explícita (no modifica disco).",
    caso: "Mueve notas.txt a la carpeta Pruebas en Documentos",
    tipo: "text",
    intent: { type: "move_files", sources: ["C:\\Users\\test\\Documents\\notas.txt"], destination: "C:\\Users\\test\\Documents\\Pruebas" },
  },
  {
    id: "F7",
    nombre: "Consultar el historial de las acciones",
    descripcion: "Lectura y formateo del historial/auditoría.",
    caso: "¿Qué hiciste hoy?",
    tipo: "text",
    intent: { type: "action_history", action: "", limit: 25 },
  },
  {
    id: "F8",
    nombre: "Detener y cancelar tareas",
    descripcion: "Cancelación de una tarea en vuelo (invalidación + checkpoints).",
    tipo: "cancel",
  },
  {
    id: "F9",
    nombre: "Estado del asistente",
    descripcion: "Consulta/transición del estado observable del asistente/controlador.",
    tipo: "state",
  },
];

fs.mkdirSync(path.dirname(OUT_JSON), { recursive: true });

function makeTest(func, intent, texto, label) {
  const intentJson = JSON.stringify(intent || null);
  let body;
  if (func.tipo === "cancel") {
    body = `
    h.state.intent = { type: "conversation" };
    h.state.chatDelayMs = 80;
    const tiempos = [];
    for (let i = 0; i < 5; i++) {
      const controller = new AsterController();
      controller.setSpeech(speech);
      const start = performance.now();
      const p = controller.sendText("Cuéntame algo largo");
      await new Promise(r => setTimeout(r, 10));
      controller.cancelTask();
      await p;
      const end = performance.now();
      tiempos.push(end - start);
    }
    h.state.chatDelayMs = 0;
    emit(tiempos);`;
  } else if (func.tipo === "state") {
    body = `
    const tiempos = [];
    for (let i = 0; i < 5; i++) {
      const controller = new AsterController();
      controller.setSpeech(speech);
      const start = performance.now();
      const stateA = (controller as any).getState?.() ?? (speech as any).state ?? "idle";
      await controller.startListening?.();
      const stateB = (controller as any).getState?.() ?? (speech as any).state ?? "idle";
      controller.stopListening?.();
      const stateC = (controller as any).getState?.() ?? (speech as any).state ?? "idle";
      const snap = JSON.stringify([stateA, stateB, stateC]);
      void snap;
      const end = performance.now();
      tiempos.push(end - start);
    }
    emit(tiempos);`;
  } else {
    body = `
    h.state.intent = ${intentJson};
    const tiempos = [];
    for (let i = 0; i < 5; i++) {
      const controller = new AsterController();
      controller.setSpeech(speech);
      const start = performance.now();
      await controller.sendText(${JSON.stringify(texto || func.caso || "")});
      const end = performance.now();
      tiempos.push(end - start);
    }
    emit(tiempos);`;
  }

  return `import { describe, it, vi } from "vitest";
const g = globalThis as any;
g.localStorage = g.localStorage || { getItem: () => "", setItem: () => {}, clear: () => {}, removeItem: () => {}, key: () => null };
g.window = g.window || { dispatchEvent: () => {}, addEventListener: () => {}, removeEventListener: () => {} };

const h = vi.hoisted(() => ({
  state: { intent: ${intentJson} as any, confidence: 0.98, chatDelayMs: 0 },
}));

vi.mock("../model/ai", () => ({
  interpret: async () => ({ intent: h.state.intent, confidence: h.state.confidence }),
  chat: async () => { if (h.state.chatDelayMs) await new Promise(r=>setTimeout(r,h.state.chatDelayMs)); return { text: "Respuesta de prueba del asistente." }; },
  describeScreen: async () => ({ text: "Pantalla de prueba." }),
  generateImage: async () => ({ text: "Imagen.", imageDataUrl: "data:image/png;base64,AA==" }),
  webSearch: async () => ({ answer: "Respuesta web sintetizada.", sources: [{ title: "Fuente", uri: "https://example.com" }] }),
}));
vi.mock("../services/automation/system", () => ({ executeAutomation: async () => "ok", openUrl: async () => "https://example.com" }));
vi.mock("../services/aster/commands", () => ({
  getProfile: async () => ({ permissions: { open_authorized_app:true, system_info:true, find_files:true, create_folder:true, create_file:true, move_files:true, action_history:true } }),
  allowedRoots: async () => ["C:\\\\Users\\\\test\\\\Documents"],
  listAllowedApps: async () => [{ name: "Calculadora", path: "calc.exe" }],
  openAuthorizedApp: async () => ({ status: "success", message: "He abierto Calculadora.", resolvedTarget: "calc.exe" }),
  systemReport: async () => ({ osName:"Windows", osVersion:"11 Pro", cpu:"Intel Core", totalMemory:"16 GB", disks:[{name:"C:", free:"100 GB", total:"512 GB"}], uptimeSeconds:3600, note:"Resumen de prueba" }),
  findFiles: async () => ([{ path: "C:\\\\Users\\\\test\\\\Documents\\\\tesis.pdf", name: "tesis.pdf", isDirectory: false, sizeBytes: 1024, sizeLabel: "1 KB", modifiedAt: "2026-11-01T10:00:00Z", scope: "documents" }]),
  prepareFileOperation: async (_req:any) => ({ id:"op-1", action:_req.kind || "op", title:"Operación", summary:"Confirmar operación de archivo", details:["Detalle simulado"], requiresConfirmation:true, expiresAt:"2099-01-01T00:00:00Z" }),
  confirmFileOperation: async () => ({ status:"success", message:"Hecho.", affected:["C:\\\\Users\\\\test\\\\Documents\\\\dest"] }),
  cancelFileOperation: async () => undefined,
  auditList: async () => ([{ id:"a1", timestamp:"2026-11-01T10:00:00Z", action:"open_authorized_app", target:"Calculadora", status:"success", summary:"Abierta" }]),
  auditStats: async () => ({ total:1, byAction:[{action:"open_authorized_app",total:1}], byStatus:[{status:"success",total:1}], confirmedOperations:0, guardedOperations:0, auditFile:"audit.jsonl" }),
  revealInFolder: async () => "",
}));
vi.mock("../services/aster/audit", () => ({ recordAction: async () => ({ id:"a1", timestamp:"2026-11-01T10:00:00Z" }), recordMetric: async () => ({ id:"m1", timestamp:"2026-11-01T10:00:00Z" }), rateInteraction: async () => undefined }));
vi.mock("../services/history/store", () => ({ saveCurrentSession: () => undefined }));

import { AsterController } from "./AsterController";
const speech = { start: async () => undefined, stopListening: () => undefined, say: async () => undefined, cancelSpeech: () => undefined, markProcessing: () => undefined, markIdle: () => undefined, state: "idle" } as any;
function emit(tiempos:number[]) {
  const sorted=[...tiempos].sort((a,b)=>a-b);
  const mediana=sorted[Math.floor(sorted.length/2)];
  console.log("E5JSON:"+JSON.stringify({id:${JSON.stringify(func.id)},label:${JSON.stringify(label||func.nombre)},tiempos:tiempos.map(t=>Math.round(t*1000)/1000),mediana:Math.round(mediana*1000)/1000,min:Math.round(sorted[0]*1000)/1000,max:Math.round(sorted[sorted.length-1]*1000)/1000}));
}
describe("E5 ${func.id}", () => {
  it(${JSON.stringify((label||func.nombre)+" x5")}, async () => {${body}
  });
});
`;
}

function runCase(func, intent, texto, label, suffix) {
  const file = path.join(SRC_DIR, `tmp-e5-${func.id}-${suffix}.test.ts`);
  fs.writeFileSync(file, makeTest(func, intent, texto, label), "utf8");
  try {
    const out = execSync(`npx vitest run src/controllers/${path.basename(file)} --reporter=verbose`, {
      cwd: process.cwd(),
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      timeout: 120000,
    });
    const m = out.match(/E5JSON:(\{.*\})/);
    if (!m) throw new Error("sin E5JSON");
    return JSON.parse(m[1]);
  } catch (e) {
    const out = String(e.stdout || "") + "\n" + String(e.stderr || "");
    const m = out.match(/E5JSON:(\{.*\})/);
    if (m) return JSON.parse(m[1]);
    throw new Error(out.split(/\r?\n/).slice(-20).join("\n"));
  } finally {
    try { fs.unlinkSync(file); } catch {}
  }
}

function stats(nums) {
  const s = [...nums].sort((a,b)=>a-b);
  const mean = nums.reduce((a,b)=>a+b,0)/nums.length;
  const med = s[Math.floor(s.length/2)];
  const variance = nums.reduce((a,b)=>a+(b-mean)*(b-mean),0)/nums.length;
  return { mediana: +med.toFixed(3), min: +s[0].toFixed(3), max: +s[s.length-1].toFixed(3), promedio: +mean.toFixed(3), desvStd: +Math.sqrt(variance).toFixed(3), rango: +(s[s.length-1]-s[0]).toFixed(3) };
}

const resultados = [];
for (const f of funcionalidades) {
  console.log(`\n=== ${f.id} ${f.nombre} ===`);
  const entry = { ...f, mediciones: [] };
  if (f.tipo === "multi-text") {
    for (let i=0;i<f.casos.length;i++) {
      const c = f.casos[i];
      const r = runCase(f, c.intent, c.texto, c.label, String(i));
      r.stats = stats(r.tiempos);
      entry.mediciones.push(r);
      console.log(`  ${c.label}: mediana ${r.mediana} ms`);
    }
  } else {
    const r = runCase(f, f.intent, f.caso, f.nombre, "0");
    r.stats = stats(r.tiempos);
    entry.mediciones.push(r);
    console.log(`  mediana ${r.mediana} ms`);
  }
  resultados.push(entry);
}

function fmt(n) { return Number(n).toFixed(3).replace(/\.?0+$/, "") || "0"; }

function tableFor(entry) {
  let md = `## ${entry.id}. ${entry.nombre}\n\n`;
  md += `**Descripción:** ${entry.descripcion}\n\n`;
  if (entry.nota) md += `> **Nota:** ${entry.nota}\n\n`;
  for (const m of entry.mediciones) {
    md += `### Caso: ${m.label}\n\n`;
    md += `#### Tiempos por repetición\n\n`;
    md += `| Repetición | Tiempo (ms) |\n|:----------:|------------:|\n`;
    m.tiempos.forEach((t, i) => { md += `| ${i + 1} | ${fmt(t)} |\n`; });
    md += `\n#### Estadísticas\n\n`;
    md += `| Métrica | Valor (ms) |\n|:-------------------|-----------:|\n`;
    md += `| **Tiempo mínimo**  | **${fmt(m.stats.min)}** |\n`;
    md += `| **Tiempo máximo**  | **${fmt(m.stats.max)}** |\n`;
    md += `| Mediana (p50)      | ${fmt(m.stats.mediana)} |\n`;
    md += `| Promedio           | ${fmt(m.stats.promedio)} |\n`;
    md += `| Rango (máx − mín)  | ${fmt(m.stats.rango)} |\n`;
    md += `| Desv. estándar     | ${fmt(m.stats.desvStd)} |\n\n`;
  }
  return md;
}

let report = `# Pruebas de rendimiento E5 — 9 funcionalidades\n\n`;
report += `- **Fecha de ejecución:** ${new Date().toISOString()}\n`;
report += `- **Repeticiones por caso:** 5\n`;
report += `- **Entorno:** orquestación/controlador con dependencias simuladas (mocks), sin IPC Tauri real, sin red real, sin escritura en disco.\n\n`;
report += `## Resumen general\n\n`;
report += `| # | Funcionalidad | Caso | Mínimo (ms) | Máximo (ms) | Mediana (ms) |\n`;
report += `|:--|:--------------|:-----|------------:|------------:|-------------:|\n`;
for (const e of resultados) {
  for (const m of e.mediciones) {
    report += `| ${e.id} | ${e.nombre} | ${m.label} | ${fmt(m.stats.min)} | ${fmt(m.stats.max)} | ${fmt(m.stats.mediana)} |\n`;
  }
}
report += `\n---\n\n`;
report += `## Detalle por funcionalidad\n\n`;
for (const e of resultados) report += tableFor(e) + `---\n\n`;
report += `**Archivos generados:**\n- \`${OUT_JSON}\`\n- \`${OUT_MD}\`\n`;

fs.writeFileSync(OUT_JSON, JSON.stringify({ fecha: new Date().toISOString(), repeticiones: 5, resultados }, null, 2));
fs.writeFileSync(OUT_MD, report);

console.log("\n" + report);
console.log(`\nGuardado: ${OUT_JSON}\nGuardado: ${OUT_MD}`);
