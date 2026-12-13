import clsx from "clsx";
import type { LucideIcon } from "lucide-react";
import { useEffect } from "react";

export interface MenuItem {
  label: string;
  icon?: LucideIcon;
  danger?: boolean;
  hint?: string;
  run: () => void;
}
export interface MenuState {
  x: number;
  y: number;
  items: MenuItem[];
}

/** Small right-click menu; closes on any outside click, scroll or Escape. */
export function ContextMenu({ menu, onClose }: { menu: MenuState | null; onClose: () => void }) {
  useEffect(() => {
    if (!menu) return;
    const close = () => onClose();
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("pointerdown", close);
    window.addEventListener("scroll", close, true);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("keydown", key);
    };
  }, [menu, onClose]);
  if (!menu) return null;
  const x = Math.min(menu.x, window.innerWidth - 200);
  const y = Math.min(menu.y, window.innerHeight - menu.items.length * 34 - 12);
  return (
    <div
      role="menu"
      onPointerDown={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
      className="fixed z-50 min-w-[180px] rounded-lg border border-line bg-s1/95 p-1 shadow-2xl backdrop-blur"
      style={{ left: x, top: y }}
    >
      {menu.items.map((it) => (
        <button
          key={it.label}
          role="menuitem"
          type="button"
          onClick={() => {
            onClose();
            it.run();
          }}
          className={clsx("flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-[12px] hover:bg-s2", it.danger ? "text-red-400" : "text-fg")}
        >
          {it.icon && <it.icon className="size-3.5" />}
          <span className="flex-1">{it.label}</span>
          {it.hint && <span className="text-[10px] text-faint">{it.hint}</span>}
        </button>
      ))}
    </div>
  );
}
