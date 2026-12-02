import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode, SelectHTMLAttributes } from "react";

export function Button({
  children,
  variant = "ghost",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "ghost" | "solid" | "danger" }) {
  const tone =
    variant === "solid"
      ? "bg-panel-2 border-line"
      : variant === "danger"
        ? "border-danger text-danger"
        : "border-line";
  return (
    <button {...props} className={`no-drag border px-2 py-1 text-left ${tone} ${props.className ?? ""}`}>
      {children}
    </button>
  );
}

export function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="block space-y-1">
      <span className="text-[11px] uppercase tracking-wide text-muted">{label}</span>
      {children}
    </label>
  );
}

export function TextInput(props: InputHTMLAttributes<HTMLInputElement>) {
  return <input {...props} className={`w-full border border-line bg-canvas px-2 py-1 ${props.className ?? ""}`} />;
}

export function SelectInput(props: SelectHTMLAttributes<HTMLSelectElement>) {
  return <select {...props} className={`w-full border border-line bg-canvas px-2 py-1 ${props.className ?? ""}`} />;
}

export function Badge({ children, tone = "muted" }: { children: ReactNode; tone?: "muted" | "warn" | "ok" }) {
  const color = tone === "warn" ? "text-warn border-warn" : tone === "ok" ? "text-ok border-ok" : "text-muted border-line";
  return <span className={`border px-1.5 py-0.5 text-[10px] uppercase tracking-wide ${color}`}>{children}</span>;
}

export function Panel({ title, children, className = "" }: { title?: string; children: ReactNode; className?: string }) {
  return (
    <section className={`min-h-0 overflow-auto border-line ${className}`}>
      {title ? <h2 className="border-b border-line px-3 py-2 text-[11px] uppercase tracking-wide text-muted">{title}</h2> : null}
      <div className="space-y-3 p-3">{children}</div>
    </section>
  );
}

export function Notice({ children }: { children: ReactNode }) {
  return <p className="border border-line bg-panel-2 px-2 py-1.5 text-muted">{children}</p>;
}
