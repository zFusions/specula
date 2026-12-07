import type { ReactElement, ReactNode, SVGProps } from "react";

type Props = SVGProps<SVGSVGElement> & {
  themeId: string;
};

function SvgBase({
  children,
  className,
  ...rest
}: SVGProps<SVGSVGElement> & { children: ReactNode }) {
  return (
    <svg
      className={className}
      viewBox="0 0 24 24"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden
      {...rest}
    >
      {children}
    </svg>
  );
}

function IconShield(props: SVGProps<SVGSVGElement>) {
  return (
    <SvgBase {...props}>
      <path
        d="M12 3.5 5.5 6.2v5.3c0 4.2 2.7 7.4 6.5 9 3.8-1.6 6.5-4.8 6.5-9V6.2L12 3.5Z"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinejoin="round"
      />
      <path
        d="M9.2 12.1 11 13.9l3.9-4"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </SvgBase>
  );
}

function IconCode(props: SVGProps<SVGSVGElement>) {
  return (
    <SvgBase {...props}>
      <path
        d="m8.5 9-3 3 3 3M15.5 9l3 3-3 3"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M11.8 19.2 12.2 4.8"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
      />
    </SvgBase>
  );
}

function IconAi(props: SVGProps<SVGSVGElement>) {
  return (
    <SvgBase {...props}>
      <circle cx="12" cy="12" r="2.4" stroke="currentColor" strokeWidth="1.65" />
      <path
        d="M12 4.5v2.2M12 17.3v2.2M4.5 12h2.2M17.3 12h2.2M6.8 6.8l1.55 1.55M15.65 15.65l1.55 1.55M6.8 17.2l1.55-1.55M15.65 8.35l1.55-1.55"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
      />
    </SvgBase>
  );
}

function IconOpenSource(props: SVGProps<SVGSVGElement>) {
  return (
    <SvgBase {...props}>
      <path
        d="M7.5 8.5c0-2.2 2-4 4.5-4s4.5 1.8 4.5 4-2 4-4.5 4"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
      />
      <path
        d="M7.5 15.5c0 2.2 2 4 4.5 4s4.5-1.8 4.5-4"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
      />
      <circle cx="7.5" cy="8.5" r="1.35" fill="currentColor" />
      <circle cx="16.5" cy="15.5" r="1.35" fill="currentColor" />
      <circle cx="12" cy="12" r="1.35" fill="currentColor" />
    </SvgBase>
  );
}

function IconLayers(props: SVGProps<SVGSVGElement>) {
  return (
    <SvgBase {...props}>
      <path
        d="M12 4 4.5 8 12 12l7.5-4L12 4Z"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinejoin="round"
      />
      <path
        d="m4.5 12 7.5 4 7.5-4M4.5 16l7.5 4 7.5-4"
        stroke="currentColor"
        strokeWidth="1.65"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </SvgBase>
  );
}

const BY_ID: Record<string, (p: SVGProps<SVGSVGElement>) => ReactElement> = {
  cybersecurity: IconShield,
  development: IconCode,
  ai: IconAi,
  open_source: IconOpenSource,
};

export function ThemeIcon({ themeId, ...props }: Props) {
  const Icon = BY_ID[themeId] ?? IconLayers;
  return <Icon {...props} />;
}

export const THEME_BLURBS: Record<string, string> = {
  ai: "Modèles, agents, recherche et industrie de l'IA",
  cybersecurity: "Failles, incidents et recherche en sécurité",
  development: "Langages, frameworks, outils et bonnes pratiques",
  open_source: "Logiciels libres, communautés et licences",
};