import { defineConfig } from "vite";
import { pagine } from "./pagine.ts";

export default defineConfig({ plugins: [pagine()] });
