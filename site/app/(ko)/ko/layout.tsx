import Frame from "@/components/Frame";
import { siteMetadata, siteViewport } from "@/lib/meta";

export const metadata = siteMetadata("ko");
export const viewport = siteViewport;

/** The root layout of the Korean pages: every route under /ko/. */
export default function KoreanLayout({ children }: { children: React.ReactNode }) {
  return <Frame lang="ko">{children}</Frame>;
}
