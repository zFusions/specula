import type { InterestAnswer } from "./ipc";

export type InterestArea = "cybersecurity" | "software" | "ai" | "systems";
export type InterestQuestion = Pick<InterestAnswer, "question_id" | "theme_id" | "keywords"> & { area: InterestArea };

export const INTEREST_QUESTIONS: InterestQuestion[] = [
  { question_id: "cyber-cve", area: "cybersecurity", theme_id: "cybersecurity", keywords: ["CVE", "zero-day", "vulnerability", "actively exploited", "faille de sécurité", "vulnérabilité exploitée"] },
  { question_id: "cloud-platforms", area: "systems", theme_id: "development", keywords: ["cloud platform", "cloud provider", "operating system", "platform update", "infrastructure cloud", "système d'exploitation", "plateforme numérique"] },
  { question_id: "ai-agents", area: "ai", theme_id: "ai", keywords: ["AI agent", "agent framework", "autonomous agent", "tool use", "agent IA", "agent autonome"] },
  { question_id: "language-ecosystem", area: "software", theme_id: "development", keywords: ["programming language", "language release", "runtime update", "programming ecosystem", "langage de programmation", "nouvelle version du langage", "environnement de programmation"] },
  { question_id: "privacy", area: "cybersecurity", theme_id: "cybersecurity", keywords: ["privacy", "surveillance", "data leak", "personal data", "vie privée", "données personnelles", "protection des données"] },
  { question_id: "open-source-projects", area: "software", theme_id: "development", keywords: ["open source project", "major open source release", "free software", "open-source community", "logiciel libre", "projet open source", "sortie majeure"] },
  { question_id: "hardware-chips", area: "systems", theme_id: "development", keywords: ["semiconductor", "processor", "chip architecture", "GPU", "hardware release", "semi-conducteur", "processeur", "matériel informatique"] },
  { question_id: "cyber-incidents", area: "cybersecurity", theme_id: "cybersecurity", keywords: ["ransomware", "cyberattack", "data breach", "malware", "rançongiciel", "cyberattaque", "fuite de données"] },
  { question_id: "frameworks-libraries", area: "software", theme_id: "development", keywords: ["framework release", "library release", "framework update", "software library", "framework", "bibliothèque logicielle", "mise à jour majeure"] },
  { question_id: "ai-performance", area: "ai", theme_id: "ai", keywords: ["model benchmark", "inference speed", "latency", "reasoning performance", "benchmark de modèle", "vitesse d'inférence", "performances du modèle"] },
  { question_id: "web-platform", area: "systems", theme_id: "development", keywords: ["browser engine", "web platform", "web standards", "database release", "moteur de navigateur", "standards du web", "base de données"] },
  { question_id: "ai-research", area: "ai", theme_id: "ai", keywords: ["AI research", "machine learning", "arXiv", "neural network", "recherche en IA", "apprentissage automatique"] },
  { question_id: "engineering-practice", area: "software", theme_id: "development", keywords: ["software architecture", "reliability engineering", "code quality", "performance optimization", "architecture logicielle", "qualité logicielle", "fiabilité logicielle"] },
  { question_id: "industry-products", area: "systems", theme_id: "development", keywords: ["technology product launch", "tech industry", "technology company acquisition", "digital service launch", "lancement de produit numérique", "entreprise technologique", "rachat technologique"] },
  { question_id: "cyber-research", area: "cybersecurity", theme_id: "cybersecurity", keywords: ["security research", "reverse engineering", "exploit", "threat intelligence", "recherche en sécurité", "analyse de malware"] },
  { question_id: "infra-outages", area: "systems", theme_id: "development", keywords: ["cloud outage", "network outage", "infrastructure", "cloud service disruption", "panne cloud", "panne réseau", "incident d'infrastructure"] },
];
