import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useState,
  type ReactNode,
} from "react";

type Tone = "ok" | "warn" | "danger" | "neutral";

export type ToastItem = {
  id: number;
  message: string;
  tone: Tone;
};

type Ctx = {
  push: (message: string, tone?: Tone) => void;
};

const ToastContext = createContext<Ctx | null>(null);

let seq = 0;
const MAX_VISIBLE = 2;
const TTL_MS = 3200;

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);

  const push = useCallback((message: string, tone: Tone = "neutral") => {
    const id = ++seq;
    setItems((prev) => {
      const next = prev.filter((x) => x.message !== message);
      const merged = [...next, { id, message, tone }];
      return merged.slice(-MAX_VISIBLE);
    });
    window.setTimeout(() => {
      setItems((t) => t.filter((x) => x.id !== id));
    }, TTL_MS);
  }, []);

  const value = useMemo(() => ({ push }), [push]);

  return (
    <ToastContext.Provider value={value}>
      {children}
      <div className="toast-stack" aria-live="polite">
        {items.map((t) => (
          <div key={t.id} className={`toast toast--${t.tone}`}>
            {t.message}
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast() {
  const ctx = useContext(ToastContext);
  if (!ctx) throw new Error("useToast dans ToastProvider");
  return ctx;
}