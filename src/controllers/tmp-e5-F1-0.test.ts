import { describe, it, vi } from "vitest";
const g = globalThis as any;
g.localStorage = g.localStorage || { getItem: () => "", setItem: () => {}, clear: () => {}, removeItem: () => {}, key: () => null };
g.window = g.window || { dispatchEvent: () => {}, addEventListener: () => {}, removeEventListener: () => {} };

const h = vi.hoisted(() => ({
  state: { intent: {"type":"open_authorized_app","app":"Calculadora"} as any, confidence: 0.98, chatDelayMs: 0 },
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
  allowedRoots: async () => ["C:\\Users\\test\\Documents"],
  listAllowedApps: async () => [{ name: "Calculadora", path: "calc.exe" }],
  openAuthorizedApp: async () => ({ status: "success", message: "He abierto Calculadora.", resolvedTarget: "calc.exe" }),
  systemReport: async () => ({ osName:"Windows", osVersion:"11 Pro", cpu:"Intel Core", totalMemory:"16 GB", disks:[{name:"C:", free:"100 GB", total:"512 GB"}], uptimeSeconds:3600, note:"Resumen de prueba" }),
  findFiles: async () => ([{ path: "C:\\Users\\test\\Documents\\tesis.pdf", name: "tesis.pdf", isDirectory: false, sizeBytes: 1024, sizeLabel: "1 KB", modifiedAt: "2026-11-01T10:00:00Z", scope: "documents" }]),
  prepareFileOperation: async (_req:any) => ({ id:"op-1", action:_req.kind || "op", title:"Operación", summary:"Confirmar operación de archivo", details:["Detalle simulado"], requiresConfirmation:true, expiresAt:"2099-01-01T00:00:00Z" }),
  confirmFileOperation: async () => ({ status:"success", message:"Hecho.", affected:["C:\\Users\\test\\Documents\\dest"] }),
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
  console.log("E5JSON:"+JSON.stringify({id:"F1",label:"Abrir aplicaciones",tiempos:tiempos.map(t=>Math.round(t*1000)/1000),mediana:Math.round(mediana*1000)/1000,min:Math.round(sorted[0]*1000)/1000,max:Math.round(sorted[sorted.length-1]*1000)/1000}));
}
describe("E5 F1", () => {
  it("Abrir aplicaciones x5", async () => {
    h.state.intent = {"type":"open_authorized_app","app":"Calculadora"};
    const tiempos = [];
    for (let i = 0; i < 5; i++) {
      const controller = new AsterController();
      controller.setSpeech(speech);
      const start = performance.now();
      await controller.sendText("Abre la calculadora");
      const end = performance.now();
      tiempos.push(end - start);
    }
    emit(tiempos);
  });
});
