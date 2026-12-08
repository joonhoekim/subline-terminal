import Frame from "@/components/Frame";
import { siteMetadata, siteViewport } from "@/lib/meta";

export const metadata = siteMetadata("en");
export const viewport = siteViewport;

/** The root layout of the English pages: the landing page and every route outside /ko/. */
export default function EnglishLayout({ children }: { children: React.ReactNode }) {
  return <Frame lang="en">{children}</Frame>;
}
