import { useRef } from "react";
import { motion } from "framer-motion";
import { cn } from "@/lib/cn";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { modalCard, modalOverlay } from "@/components/ui";

export function SealOverlay({
  children,
  label,
  active,
  inert = false,
}: {
  children: React.ReactNode;
  label: string;
  active: boolean;
  inert?: boolean;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, active && !inert);
  return (
    <motion.div
      inert={inert ? true : undefined}
      className={modalOverlay}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.18 }}
    >
      <motion.div
        ref={ref}
        tabIndex={-1}
        role="alertdialog"
        aria-modal="true"
        aria-label={label}
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: 6 }}
        transition={{ duration: 0.2, ease: [0.4, 0, 0.2, 1] }}
        className={cn(modalCard, "px-6 py-6 outline-none")}
      >
        {children}
      </motion.div>
    </motion.div>
  );
}
