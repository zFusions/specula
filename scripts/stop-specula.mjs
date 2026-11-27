import { execSync } from "node:child_process";
import process from "node:process";

if (process.platform === "win32") {
  try {
    execSync("taskkill /IM specula.exe /F /T", { stdio: "ignore" });
  } catch {
    // Aucune instance — ok.
  }
}