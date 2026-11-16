/**
 * Benchmark E5 extendido: funcionalidades faltantes (5 repeticiones c/u)
 * - mover carpetas y archivos
 * - consultar información básica del sistema
 * - crear carpetas y archivos
 * - consultar historial de acciones
 * - detener/cancelar una tarea en ejecución
 * - estado del asistente
 *
 * Ejecutar: node scripts/perf/run-e5-benchmark-extra.js
 */
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const SRC_DIR = path.resolve("src/controllers");
const OUT = path.resolve("docs/perf/raw/e5-benchmark-extra.jsonl");

const casos = [
  { id: "E5-EX-01", nombre: "Crear carpeta (preparación/confirmación)", tipo: "text", texto: "Crea una carpeta llamada Pruebas rendimiento en Documentos", intent: { type: "create_folder", path: "C:\\Users\\test\\Documents\\Pruebas rendimiento" } },
  { id: "E5-EX-02", nombre: "Crear archivo (preparación/confirmación)", tipo: "text", texto: "Crea un archivo notas.txt en Documentos", intent: { type: "create_file", path: "C:\\Users\\test\\Documents\\notas.txt" } },
  { id: "E5-EX-03", nombre: "Mover carpetas/archivos (preparación/confirmación)", tipo: "text", texto: "Mueve notas.txt a la carpeta Pruebas en Documentos", intent: { type: "move_files", sources: ["C:\\Users\\test\\Documents\\notas.txt"], destination: "C:\\Users\\test\\Documents\\Pruebas" } },
  { id: "E5-EX-04", nombre: "Consultar información básica del sistema", tipo: "text", texto: "Dame un resumen del sistema", intent: { type: "system_info", topic: "resumen" } },
  { id: "E5-EX-05", nombre: "Consultar historial de acciones", tipo: "text", texto: "¿Qué hiciste hoy?", intent: { type: "action_history", action: "", limit: 25 } },
  { id: "E5-EX-06", nombre: "Detener/cancelar tarea en ejecución", tipo: "cancel" },
  { id: "E5-EX-07", nombre: "Consultar estado del asistente", tipo: "state" },
];

fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, "");

function makeTest(caso) {
  const intentJson = JSON.stringify(caso.intent || null);
  let body;
  if (caso.tipo === "text") {
    body = `
    h.state.intent = ${intentJson};
    const tiempos = [];
    for (let i = 0; i < 5; i++) {
      const controller = new AsterController();
      controller.setSpeech(speech);
      const start = performance.now();
      await controller.sendText(${JSON.stringify(caso.texto)});
      const end = performance.now();
      tiempos.push(end - start);
    }
    report(tiempos);`;
  } else if (caso.tipo === "cancel") {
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
    report(tiempos);`;
  } else {
    body = `
    const tiempos = [];
    for (let i = 0; i < 5; i++) {
      const controller = new AsterController();
      controller.setSpeech(speech);
      const start = performance.now();
      const s1 = controller.getState?.() ?? "unknown";
      await controller.startListening?.();
      const s2 = controller.getState?.() ?? "unknown";
      controller.stopListening?.();
      const s3 = controller.getState?.() ?? "unknown";
      void s1; void s2; void s3;
      const end = performance.now();
      tiempos.push(end - start);
    }
    report(tiempos);`;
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
  chat: async () => { if (h.state.chatDelayMs) await new Promise(r=>setTimeout(r,h.state.chatDelayMs)); return { text: "Respuesta de prueba." }; },
  describeScreen: async () => ({ text: "Pantalla." }),
  generateImage: async () => ({ text: "Imagen.", imageDataUrl: "data:image/png;base64,AA==" }),
  webSearch: async () => ({ answer: "Resp.", sources: [{ title: "F", uri: "https://example.com" }] }),
}));
vi.mock("../services/automation/system", () => ({ executeAutomation: async () => "ok", openUrl: async () => "https://example.com" }));
vi.mock("../services/aster/commands", () => ({
  getProfile: async () => ({ permissions: { open_authorized_app:true, system_info:true, find_files:true, create_folder:true, create_file:true, move_files:true, action_history:true } }),
  allowedRoots: async () => ["C:\\\\Users\\\\test\\\\Documents"],
  listAllowedApps: async () => [],
  openAuthorizedApp: async () => ({ status: "success", message: "ok", resolvedTarget: "calc.exe" }),
  systemReport: async () => ({ osName:"Windows", osVersion:"11", cpu:"CPU", totalMemory:"16 GB", disks:[], uptimeSeconds:100, note:"ok" }),
  findFiles: async () => [],
  prepareFileOperation: async (_req:any) => ({ id:"op-1", action:_req.kind, title:"op", summary:"Confirmar operación", details:[], requiresConfirmation:true, expiresAt:"2099-01-01T00:00:00Z" }),
  confirmFileOperation: async () => ({ status:"success", message:"Hecho.", affected:["C:\\\\Users\\\\test\\\\Documents\\\\dest"] }),
  cancelFileOperation: async () => undefined,
  auditList: async () => [{ id:"a1", timestamp:"2026-11-01T10:00:00Z", action:"open_authorized_app", target:"calc", status:"success", summary:"ok" }],
  auditStats: async () => ({ total:1, byAction:[{action:"open_authorized_app",total:1}], byStatus:[{status:"success",total:1}], confirmedOperations:0, guardedOperations:0, auditFile:"audit.jsonl" }),
  revealInFolder: async () => "",
}));
vi.mock("../services/aster/audit", () => ({ recordAction: async () => ({ id:"a1", timestamp:"2026-11-01T10:00:00Z" }), recordMetric: async () => ({ id:"m1", timestamp:"2026-11-01T10:00:00Z" }), rateInteraction: async () => undefined }));
vi.mock("../services/history/store", () => ({ saveCurrentSession: () => undefined }));

import { AsterController } from "./AsterController";

const speech = { start: async () => undefined, stopListening: () => undefined, say: async () => undefined, cancelSpeech: () => undefined, markProcessing: () => undefined, markIdle: () => undefined, state: "idle" } as any;
function report(tiempos:number[]) {
  const sorted=[...tiempos].sort((a,b)=>a-b);
  const mediana=sorted[Math.floor(sorted.length/2)];
  const line=JSON.stringify({id:${JSON.stringify(caso.id)},nombre:${JSON.stringify(caso.nombre)},tiempos:tiempos.map(t=>Math.round(t*100)/100),mediana:Math.round(mediana*100)/100,min:Math.round(sorted[0]*100)/100,max:Math.round(sorted[sorted.length-1]*100)/100});
  console.log("E5JSON:"+line);
}

describe("E5 extra ${caso.id}", () => {
  it("${caso.nombre} x5", async () => {${body}
  });
});
`;
}

const summary = [];
for (const caso of casos) {
  console.log(`\n▶ ${caso.id} — ${caso.nombre}`);
  const file = path.join(SRC_DIR, `tmp-extra-${caso.id}.test.ts`);
  fs.writeFileSync(file, makeTest(caso), "utf8");
  try {
    const out = execSync(`npx vitest run src/controllers/${path.basename(file)} --reporter=verbose`, {
      cwd: process.cwd(),
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      timeout: 120000,
    });
    const m = out.match(/E5JSON:(\{.*\})/);
    if (m) {
      const obj = JSON.parse(m[1]);
      fs.appendFileSync(OUT, JSON.stringify(obj) + "\n");
      summary.push(obj);
      console.log(`  ✓ mediana ${obj.mediana} ms  [${obj.tiempos.join(", ")}]`);
    } else {
      console.log("  ⚠ sin JSON en salida");
    }
  } catch (e) {
    const out = String(e.stdout || "") + "\n" + String(e.stderr || "");
    const m = out.match(/E5JSON:(\{.*\})/);
    if (m) {
      const obj = JSON.parse(m[1]);
      fs.appendFileSync(OUT, JSON.stringify(obj) + "\n");
      summary.push(obj);
      console.log(`  ✓ mediana ${obj.mediana} ms  [${obj.tiempos.join(", ")}] (con ruido stderr)`);
    } else {
      console.log("  ✗ fallo");
      console.log(out.split(/\r?\n/).slice(-25).join("\n"));
    }
  } finally {
    try { fs.unlinkSync(file); } catch {}
  }
}

console.log("\n" + "=".repeat(84));
console.log("RESUMEN E5 — funcionalidades faltantes (5 repeticiones por funcionalidad)");
console.log("=".repeat(84));
console.log("ID         | Mediana ms | Mín ms | Máx ms | Funcionalidad");
console.log("-----------|-----------:|-------:|-------:|---------------------------------------------");
for (const r of summary) {
  console.log(`${r.id.padEnd(10)} | ${String(r.mediana).padStart(10)} | ${String(r.min).padStart(6)} | ${String(r.max).padStart(6)} | ${r.nombre}`);
}
console.log(`\nTotal: ${summary.length}/${casos.length} funcionalidades medidas`);
console.log("JSONL:", OUT);
