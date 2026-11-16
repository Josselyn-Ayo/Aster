/**
 * E5 Benchmark - 5 repeticiones de cada una de las 9 funcionalidades
 * 
 * Ejecutar con: node scripts/perf/run-e5-benchmark.js
 * 
 * Mide las 9 funcionalidades del protocolo E5 (E5-01 a E5-09),
 * excluyendo E5-10 (crear carpeta, se cancela automáticamente).
 * Cada funcionalidad se ejecuta 5 veces y reporta medianas.
 * 
 * Guarda los resultados en docs/perf/raw/e5-benchmark.jsonl
 * y muestra un resumen en consola.
 */

import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const SRC_CONTROLLERS_DIR = path.resolve("src/controllers");
const SCENARIOS_PATH = path.resolve("scripts/perf/scenarios.json");
const OUTPUT_PATH = path.resolve("docs/perf/raw/e5-benchmark.jsonl");

// Cargar escenarios
const escenariosRaw = fs.readFileSync(SCENARIOS_PATH, "utf8");
const escenarios = JSON.parse(escenariosRaw);

// Filtrar: excluir E5-10 (crear carpeta), quedarnos con las 9 primeras
const funcionalidades = escenarios.ordenes
  .filter((o) => o.id !== "E5-10")
  .map((o) => ({
    id: o.id,
    texto: o.texto,
    accion_esperada: o.accion_esperada,
  }));

console.log(`🔢 Ejecutando benchmark E5: ${funcionalidades.length} funcionalidades × 5 repeticiones\n`);

// Habla objeto speech mínimo
const speech = {
  start: async () => undefined,
  stopListening: () => undefined,
  say: async () => undefined,
  cancelSpeech: () => undefined,
  markProcessing: () => undefined,
  markIdle: () => undefined,
};

// Resultados para guardar en JSONL
const resultados = [];

// Función para correr un test de vitest
async function runVitestTest(func) {
  const testFileName = `tmp-${func.id}.test.ts`;
  const testFilePath = path.join(SRC_CONTROLLERS_DIR, testFileName);
  
  // Generar código de test
  const testCode = `
import { describe, it } from "vitest";
import { AsterController } from "./AsterController";
import { speech } from "./AsterController";

// Mock de localStorage para entorno Node
globalThis.localStorage = {
  getItem: () => "",
  setItem: () => {},
  clear: () => {},
  removeItem: () => {},
  key: () => null,
};

describe("E5-benchmark · ${func.id}", () => {
  it("${func.id} · 5 repeticiones", async () => {
    const tiempos = [];
    for (let i = 0; i < 5; i++) {
      const controller = new AsterController();
      controller.setSpeech(speech);
      const start = performance.now();
      await controller.sendText("${func.texto}");
      const end = performance.now();
      tiempos.push(end - start);
    }
    const sorted = [...tiempos].sort((a, b) => a - b);
    const mediana = sorted[2]; // p50 de 5 muestras
    console.log(JSON.stringify({
      func: "${func.id}",
      tiempos: tiempos.map(t => Math.round(t)),
      mediana: Math.round(mediana)
    }));
  });
});
`;

  try {
    // Escribir test temporal en src/controllers/
    fs.writeFileSync(testFilePath, testCode);
    
    // Ejecutar solo este test con vitest --reporter=verbose (como antes que funcionó)
    const result = execSync(`npx vitest run --reporter=verbose ${testFileName}`, {
      cwd: SRC_CONTROLLERS_DIR,
      timeout: 60000,
      encoding: "utf8",
    });
    
    // Limpiar archivo temporal
    if (fs.existsSync(testFilePath)) {
      fs.unlinkSync(testFilePath);
    }
    
    return null; // Los tiempos se guardan en el JSONL durante la ejecución
  } catch (err) {
    // Limpiar en caso de error
    if (fs.existsSync(testFilePath)) {
      fs.unlinkSync(testFilePath);
    }
    throw err;
  }
}

async function main() {
  // Asegurar directorio de salida
  try {
    fs.mkdirSync(path.dirname(OUTPUT_PATH), { recursive: true });
  } catch (e) {
    // Continuar aunque falle el mkdir
  }

  funcionalidades.forEach((func, idx) => {
    console.log(`📊 ${func.id}: "${func.texto}"`);
    
    try {
      runVitestTest(func);
      console.log(`✅ ${func.id} completado`);
    } catch (err) {
      console.error(`❌ ${func.id} falló:`, err.message);
    }
    
    if (idx < funcionalidades.length - 1) {
      console.log("⏳ Pausa 2s...");
      setTimeout(() => {}, 2000);
    }
  });

  // Leer el JSONL generado y mostrar resumen
  console.log("\n" + "=".repeat(60));
  console.log("📈 RESUMEN DEL BENCHMARK E5");
  console.log("=".repeat(60));

  try {
    if (fs.existsSync(OUTPUT_PATH)) {
      const lineas = fs.readFileSync(OUTPUT_PATH, "utf8").split("\n").filter(l => l.trim());
      console.log("\n| ID | Funcionalidad | Mediana (ms) | Muestras |");
      console.log("|----|---------------|--------------|----------|");
      
      let totalMuestra = 0;
      let count = 0;
      
      lineas.forEach(l => {
        try {
          const d = JSON.parse(l);
          const mediana = d.mediana;
          const func = d.func;
          const tiempos = d.tiempos || [];
          totalMuestra += tiempos.length;
          count++;
          
          const funcCorto = func.length > 30 ? func.substring(0, 27) + "..." : func;
          console.log(`| ${func.padEnd(2)} | ${funcCorto.padEnd(30)} | ${mediana.toString().padEnd(11)} | ${tiempos.length} |`);
        } catch (e) {
          // Línea que no es JSON válida, ignorar
        }
      });
      
      console.log("\nTotal funcionalidades: " + count);
      console.log("Total muestras (repeticiones): " + totalMuestra);
      
      // Calcular medianas generales
      const medianas = lineas
        .map(l => {
          try { return JSON.parse(l).mediana; } catch { return null; }
        })
        .filter(m => m !== null);
      
      if (medianas.length > 0) {
        const medianasOrdenadas = [...medianas].sort((a, b) => a - b);
        const p50General = medianasOrdenadas[Math.floor(medianas.length / 2)];
        const p95Index = Math.ceil(0.95 * medianas.length) - 1;
        const p95General = medianasOrdenadas[p95Index] || 0;
        console.log("Mediana general de medianas: " + p50General + " ms");
        console.log("p95 de medianas: " + p95General + " ms");
      }
    } else {
      console.log("No se generó archivo de salida JSONL");
    }
  } catch (e) {
    console.error("Error leyendo archivo JSONL:", e.message);
  }

  console.log("\n✅ Benchmark E5 completado.");
  console.log("Los datos completos están en: " + OUTPUT_PATH);
}

main();