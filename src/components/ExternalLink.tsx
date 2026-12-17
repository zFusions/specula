import type { ReactNode } from "react";
import { errorMessage, openExternal } from "../lib/ipc";
import { useToast } from "../lib/toast";
import { useT } from "../i18n";

/**
 * Lien d'article externe : ouvert dans le navigateur système via le plugin
 * opener (jamais dans la WebView de l'application).
 */
export function ExternalLink({
  href,
  children,
  className,
}: {
  href: string;
  children: ReactNode;
  className?: string;
}) {
  const toast = useToast();
  const { t } = useT();
  return (
    <a
      href={href}
      className={className}
      rel="noreferrer noopener"
      onClick={(event) => {
        event.preventDefault();
        openExternal(href).catch((e) =>
          toast.push(`${t.common.openLinkError} : ${errorMessage(e)}`, "danger")
        );
      }}
    >
      {children}
    </a>
  );
}
