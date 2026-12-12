import { useTranslations } from "@vibeshape/i18n"
import { Button } from "@vibeshape/ui/components/button"
import { cn } from "@vibeshape/ui/lib/cn"
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Cable,
  Download,
  HardDrive,
  LockKeyhole,
  Menu,
  Monitor,
  X,
} from "lucide-react"
import {
  type MouseEvent,
  type ReactNode,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react"
import { type DesktopRelease, useDesktopRelease } from "./desktop-release"
import { HeroVisual } from "./hero-visual"
import { articles, editorUrl, referenceUrl, releasesUrl, repository } from "./links"
import { AnimatedScene, FeatureVisual, PrintVisual } from "./spatial-visuals"
import { type WorkflowStage, WorkflowVisual } from "./workflow-visual"

const assetUrl = (path: string) => `${import.meta.env.BASE_URL}${path}`
const subscribeToHash = (notify: () => void) => {
  window.addEventListener("hashchange", notify)
  return () => window.removeEventListener("hashchange", notify)
}
const getHash = () => window.location.hash

function focusSection(hash: string) {
  const section = document.getElementById(hash.slice(1))
  if (!section) return
  section.scrollIntoView()
  section.querySelector<HTMLHeadingElement>("h2")?.focus({ preventScroll: true })
}

function ActionLink({
  href,
  children,
  secondary = false,
}: {
  href: string
  children: ReactNode
  secondary?: boolean
}) {
  return (
    <Button
      asChild
      variant={secondary ? "outline" : "default"}
      className="h-auto min-h-12 whitespace-normal rounded-lg px-5 py-3 text-sm font-semibold"
    >
      <a href={href}>{children}</a>
    </Button>
  )
}

function Eyebrow({ children }: { children: ReactNode }) {
  return (
    <p className="section-label mb-5 flex items-center gap-3 font-mono text-xs font-semibold tracking-widest text-primary">
      {children}
    </p>
  )
}

function Header() {
  const t = useTranslations()
  const [menuOpen, setMenuOpen] = useState(false)
  const links = [
    { href: "#workflow", label: t("nav.workflow") },
    { href: "#features", label: t("nav.features") },
    { href: "#documentation", label: t("nav.docs") },
    { href: "#downloads", label: t("nav.downloads") },
  ]
  const closeNavigation = (event: MouseEvent<HTMLAnchorElement>, href: string) => {
    const modified = [event.metaKey, event.ctrlKey, event.shiftKey, event.altKey].includes(true)
    if (event.button !== 0 || modified) return
    setMenuOpen(false)
    if (window.location.hash !== href) return
    event.preventDefault()
    requestAnimationFrame(() => {
      if (window.location.hash === href) focusSection(href)
    })
  }
  return (
    <header className="site-header sticky top-0 z-30">
      <div className="mx-auto flex min-h-16 max-w-7xl items-center justify-between gap-2 px-5 sm:min-h-18 sm:px-6 lg:px-12">
        <a
          href="#overview"
          aria-label="VibeShape"
          className="wordmark flex shrink-0 items-center gap-2 text-xl"
        >
          <img src={assetUrl("brand/logo-mark.png?v=benchy-mesh")} alt="" width="32" height="32" />
          VibeShape
        </a>
        <nav
          aria-label={t("nav.label")}
          className="hidden items-center gap-5 text-sm md:flex lg:gap-8"
        >
          {links.map(({ href, label }) => (
            <a
              key={href}
              href={href}
              onClick={(event) => closeNavigation(event, href)}
              className="py-3 font-medium transition-colors hover:text-primary"
            >
              {label}
            </a>
          ))}
        </nav>
        <div className="flex items-center gap-1 lg:gap-3">
          <a
            href={repository}
            aria-label={t("nav.github")}
            className="hidden items-center gap-1 px-2 text-sm hover:underline lg:flex"
          >
            {t("nav.github")} <ArrowUpRight size={14} />
          </a>
          <Button asChild className="header-action h-10 rounded-md px-3 max-[360px]:hidden sm:px-4">
            <a href={editorUrl}>
              {t("nav.open")}
              <ArrowUpRight className="max-sm:hidden" />
            </a>
          </Button>
          <Button
            variant="ghost"
            size="icon"
            className="hover:bg-white/10 hover:text-white md:hidden"
            aria-label={t("nav.menu")}
            aria-expanded={menuOpen}
            aria-controls="mobile-navigation"
            onClick={() => setMenuOpen(!menuOpen)}
          >
            {menuOpen ? <X /> : <Menu />}
          </Button>
        </div>
      </div>
      {menuOpen && (
        <nav
          id="mobile-navigation"
          aria-label={t("nav.label")}
          className="flex flex-col border-t border-border px-6 pb-4 md:hidden"
        >
          {links.map(({ href, label }) => (
            <a
              key={href}
              href={href}
              onClick={(event) => closeNavigation(event, href)}
              className="rounded-lg py-3 text-sm hover:text-primary"
            >
              {label}
            </a>
          ))}
        </nav>
      )}
    </header>
  )
}

function Hero() {
  const t = useTranslations("hero")
  const clip = useRef<HTMLVideoElement>(null)
  const [unavailable, setUnavailable] = useState(false)
  const playEdit = () => {
    if (window.location.hash === "#edit") focusSection("#edit")
    else window.location.hash = "#edit"
    // Native controls remain available if the browser blocks scripted playback.
    void clip.current?.play().catch(() => {})
  }
  return (
    <div className="studio">
      <section id="overview" className="workbench">
        <img
          className="plate"
          src={assetUrl("media/bearing-plate.webp")}
          alt={t("plate")}
          width="1942"
          height="809"
          fetchPriority="high"
        />
        <div className="pitch relative mx-auto max-w-7xl px-5 sm:px-6 lg:px-12">
          <h1 id="main-heading" tabIndex={-1} className="hero-title outline-none">
            {t.rich("title", { accent: (chunks) => <span className="block">{chunks}</span> })}
          </h1>
          <p className="hero-description">{t("description")}</p>
          <div className="hero-actions flex flex-wrap items-center gap-x-7 gap-y-2">
            <ActionLink href={editorUrl}>
              {t("primary")}
              <ArrowUpRight />
            </ActionLink>
            <button
              type="button"
              onClick={playEdit}
              className="watch cursor-pointer inline-flex min-h-11 items-center gap-2 text-sm font-medium hover:underline"
            >
              {t("secondary")}
            </button>
          </div>
          <p className="mt-4 text-sm text-muted-foreground">{t("note")}</p>
        </div>
      </section>
      <section
        id="edit"
        className="mx-auto grid max-w-7xl items-center gap-7 px-5 py-14 sm:px-6 md:grid-cols-[minmax(0,3fr)_minmax(0,5fr)] lg:gap-12 lg:px-12 lg:py-24"
      >
        <div>
          <h2 tabIndex={-1}>{t("editTitle")}</h2>
          <p className="mt-5 max-w-md leading-relaxed text-muted-foreground">{t("steps")}</p>
          <a
            className="mt-6 inline-flex min-h-11 items-center gap-2 font-medium hover:underline"
            href={assetUrl("models/bearing-plate.vshape")}
            download
          >
            <Download size={18} />
            {t("download")}
          </a>
          <p className="max-w-sm text-sm leading-relaxed text-muted-foreground">{t("open")}</p>
        </div>
        {unavailable ? (
          <img
            width="1792"
            height="1120"
            src={assetUrl("media/bore-edit.webp")}
            alt={t("recording")}
          />
        ) : (
          <video
            ref={clip}
            width="1920"
            height="1200"
            aria-label={t("recording")}
            className="aspect-[8/5] w-full rounded-md border border-white/15"
            controls
            muted
            playsInline
            preload="none"
            poster={assetUrl("media/bore-edit.webp")}
            src={assetUrl("media/bore-edit.mp4")}
            onError={() => setUnavailable(true)}
          />
        )}
      </section>
    </div>
  )
}

function UseCases() {
  const t = useTranslations()
  return (
    <section className="mx-auto max-w-7xl px-6 py-16 lg:px-12 lg:py-24">
      <h2>{t("intro.title")}</h2>
      <div className="mt-10 grid items-start gap-12 md:grid-cols-2 lg:gap-20">
        <div id="housing" className="hero-scroll-frame">
          <HeroVisual
            source={assetUrl("media/hero-intro-return.mp4")}
            loopSource={assetUrl("media/hero-float.mp4")}
            poster={assetUrl("media/hero-model.jpg")}
            description={t("hero.illustration")}
          />
          <h3 className="mb-2 mt-6 text-xl font-medium">{t("intro.enclosure")}</h3>
          <p className="max-w-md leading-relaxed text-muted-foreground">
            {t("intro.enclosureBody")}
          </p>
        </div>
        <div>
          <PrintVisual />
          <h3 className="mb-2 mt-6 text-xl font-medium">{t("intro.spacer")}</h3>
          <p className="max-w-md leading-relaxed text-muted-foreground">{t("intro.spacerBody")}</p>
        </div>
      </div>
    </section>
  )
}

function Features() {
  const t = useTranslations("features")
  const features = ["sketch", "solid", "assembly", "print", "privacy", "agent"] as const
  return (
    <section id="features" className="scroll-mt-24 border-y border-border bg-panel/60">
      <div className="mx-auto max-w-7xl px-6 py-20 lg:px-12 lg:py-28">
        <div className="flex flex-wrap items-end justify-between gap-6">
          <h2 tabIndex={-1}>{t("title")}</h2>
          <p className="max-w-sm text-base leading-relaxed text-muted-foreground">
            {t("description")}
          </p>
        </div>
        <div className="my-12 grid gap-x-14 gap-y-10 sm:grid-cols-2 lg:grid-cols-3">
          {features.map((id) => (
            <AnimatedScene key={id} className="feature-scene border-t border-border pt-5">
              <FeatureVisual kind={id} />
              <h3 className="mb-3 text-lg font-medium tracking-tight">{t(id)}</h3>
              <p className="text-sm leading-relaxed text-muted-foreground">{t(`${id}Body`)}</p>
            </AnimatedScene>
          ))}
        </div>
        <div className="mt-6 flex flex-wrap justify-between gap-3 text-xs leading-relaxed text-muted-foreground">
          <p className="max-w-2xl">{t("scope")}</p>
          <a
            href={referenceUrl("docs/product/feature-matrix.md")}
            className="inline-flex items-center gap-1 text-primary hover:underline"
          >
            {t("matrix")}
            <ArrowUpRight size={13} />
          </a>
        </div>
      </div>
    </section>
  )
}

function Workflow() {
  const t = useTranslations("workflow")
  const [stage, setStage] = useState<WorkflowStage>("shape")
  return (
    <section
      id="workflow"
      className="workflow-section relative isolate border-y border-border bg-panel/60"
    >
      <div className="relative mx-auto max-w-7xl px-5 py-10 sm:px-6 lg:px-12 lg:py-20">
        <h2 tabIndex={-1}>{t("title")}</h2>
        <AnimatedScene className="workflow-scene mt-6 grid overflow-hidden rounded-2xl border border-border bg-background md:mt-8 md:grid-cols-[2fr_3fr] md:grid-rows-[auto_auto]">
          <fieldset
            aria-label={t("diagram")}
            className="flex flex-wrap justify-center gap-1 self-end p-3 md:justify-start md:px-5 md:pt-6 lg:px-10"
          >
            {(["sketch", "shape", "export"] as const).map((key) => (
              <Button
                key={key}
                variant={stage === key ? "default" : "ghost"}
                onClick={() => setStage(key)}
                aria-pressed={stage === key}
                className="h-11 rounded-lg px-3"
              >
                {t(key)}
              </Button>
            ))}
          </fieldset>
          <WorkflowVisual key={stage} stage={stage} />
          <div className="border-t border-border p-5 md:border-0 md:pt-3 lg:px-10">
            <div aria-live="polite" className="md:min-h-40">
              <p className="font-mono text-sm text-primary">{t(`${stage}Detail`)}</p>
              <h3 className="my-3 text-2xl font-semibold tracking-tight">{t(`${stage}Title`)}</h3>
              <p className="max-w-md text-sm leading-relaxed text-muted-foreground">
                {t(`${stage}Body`)}
              </p>
            </div>
            <div className="mt-6 flex flex-wrap items-center gap-4">
              <ActionLink href={editorUrl}>
                {t("action")}
                <ArrowUpRight />
              </ActionLink>
              <a
                href="#docs/getting-started"
                className="inline-flex items-center gap-2 text-sm font-medium text-primary hover:underline"
              >
                {t("guide")}
                <ArrowRight size={15} />
              </a>
            </div>
          </div>
        </AnimatedScene>
      </div>
    </section>
  )
}

function AgentSection() {
  const t = useTranslations("ai")
  return (
    <section className="border-b border-border">
      <div className="mx-auto grid max-w-7xl gap-12 px-6 py-20 md:grid-cols-2 lg:gap-20 lg:px-12 lg:py-24">
        <div>
          <h2>{t("title")}</h2>
          <p className="mt-5 text-sm leading-relaxed text-muted-foreground">{t("description")}</p>
          <a
            href="#docs/mcp"
            className="mt-6 inline-flex items-center gap-2 text-sm font-medium text-primary hover:underline"
          >
            {t("action")}
            <ArrowRight size={15} />
          </a>
        </div>
        <AnimatedScene className="agent-scene self-center overflow-hidden rounded-xl border border-border bg-background shadow-sm">
          <div className="flex items-center gap-2 border-b border-border px-6 py-4 text-xs text-muted-foreground">
            <Cable size={15} />
            {t("terminalLabel")}
          </div>
          <div className="p-6 sm:p-8">
            <p className="border-l-2 border-primary pl-4 text-lg font-medium leading-relaxed tracking-tight">
              {t("prompt")}
            </p>
            <ol className="my-7 space-y-5">
              {(["inspect", "draft", "review", "export"] as const).map((key) => (
                <li key={key} className="flex gap-4 text-xs leading-relaxed">
                  <ArrowRight size={14} className="shrink-0 text-primary" aria-hidden="true" />
                  {t(key)}
                </li>
              ))}
            </ol>
            <p className="border-t border-border pt-5 text-xs leading-relaxed text-muted-foreground">
              {t("note")}
            </p>
          </div>
        </AnimatedScene>
      </div>
    </section>
  )
}

function Documentation() {
  const t = useTranslations()
  return (
    <section
      id="documentation"
      className="mx-auto max-w-7xl scroll-mt-24 px-6 py-20 lg:px-12 lg:py-28"
    >
      <div className="flex flex-wrap items-end justify-between gap-5">
        <h2 tabIndex={-1}>{t("docs.title")}</h2>
        <p className="max-w-sm text-sm leading-relaxed text-muted-foreground">
          {t("docs.description")}
        </p>
      </div>
      <div className="mt-10 grid gap-x-16 md:grid-cols-2">
        {articles.map(({ id }) => (
          <a key={id} href={`#docs/${id}`} className="group border-t border-border py-5">
            <h3 className="mb-2 flex items-center justify-between gap-3 text-lg font-medium tracking-tight group-hover:text-primary">
              {t(`articles.${id}.title`)}
              <ArrowRight size={18} />
            </h3>
            <p className="max-w-md text-sm leading-relaxed text-muted-foreground">
              {t(`articles.${id}.summary`)}
            </p>
          </a>
        ))}
      </div>
      <a
        href={referenceUrl("docs/README.md")}
        className="mt-7 inline-flex items-center gap-2 text-sm font-medium text-primary hover:underline"
      >
        {t("docs.all")}
        <ArrowUpRight size={15} />
      </a>
    </section>
  )
}

function DesktopInstallerCard({
  platform,
  release,
}: {
  platform: "mac" | "windows"
  release: DesktopRelease | null
}) {
  const t = useTranslations("downloads")
  const copy = {
    mac: {
      title: "installers",
      status: "installerStatus",
      version: "installerVersion",
      body: "installerBody",
      action: "desktopAction",
    },
    windows: {
      title: "windowsTitle",
      status: "windowsStatus",
      version: "windowsVersion",
      body: "windowsBody",
      action: "windowsAction",
    },
  } as const
  const messages = copy[platform]
  return (
    <div className="flex flex-col rounded-xl border border-border bg-background p-7">
      <Download size={24} strokeWidth={1.5} className="mb-8 text-muted-foreground" />
      <h3 className="text-xl font-medium tracking-tight">{t(messages.title)}</h3>
      <p aria-live="polite" className="mt-2 text-xs font-medium text-primary">
        {release ? t(messages.version, { version: release.version }) : t(messages.status)}
      </p>
      <p className="mb-7 mt-3 flex-1 text-sm leading-relaxed text-muted-foreground">
        {t(messages.body)}
      </p>
      <a href={releasesUrl} className="mb-4 text-sm text-primary hover:underline">
        {t("releases")}
      </a>
      <ActionLink href={release ? release.downloadUrl : releasesUrl} secondary>
        {release ? t(messages.action) : t("desktopReleasesAction")}
        <ArrowUpRight size={16} />
      </ActionLink>
    </div>
  )
}

function Downloads() {
  const t = useTranslations("downloads")
  const releases = useDesktopRelease()
  return (
    <section id="downloads" className="scroll-mt-24 border-y border-border bg-panel/60">
      <div className="mx-auto max-w-7xl px-6 py-20 lg:px-12 lg:py-28">
        <h2 tabIndex={-1}>{t("title")}</h2>
        <p className="mt-5 max-w-xl text-base leading-relaxed text-muted-foreground">
          {t("description")}
        </p>
        <div className="mt-10 grid gap-4 lg:grid-cols-2">
          <div className="flex flex-col rounded-xl border border-primary/40 bg-background p-7">
            <div className="mb-8 flex min-h-6 items-center justify-between">
              <Monitor size={24} strokeWidth={1.5} className="text-primary" />
              <span className="text-xs text-primary">{t("recommended")}</span>
            </div>
            <h3 className="text-xl font-medium tracking-tight">{t("browser")}</h3>
            <p className="mb-7 mt-3 flex-1 text-sm leading-relaxed text-muted-foreground">
              {t("browserBody")}
            </p>
            <ActionLink href={editorUrl}>
              {t("browserAction")}
              <ArrowUpRight size={16} />
            </ActionLink>
          </div>
          <div className="flex flex-col rounded-xl border border-border bg-background p-7">
            <HardDrive size={24} strokeWidth={1.5} className="mb-8 text-primary" />
            <h3 className="text-xl font-medium tracking-tight">{t("local")}</h3>
            <p className="mb-7 mt-3 flex-1 text-sm leading-relaxed text-muted-foreground">
              {t("localBody")}
            </p>
            <a
              href={referenceUrl("docs/desktop-macos.md")}
              className="mb-4 text-sm text-primary hover:underline"
            >
              {t("desktop")}
            </a>
            <ActionLink href="#docs/local-installation" secondary>
              {t("localAction")}
              <ArrowRight size={16} />
            </ActionLink>
          </div>
          <DesktopInstallerCard platform="mac" release={releases.mac} />
          <DesktopInstallerCard platform="windows" release={releases.windows} />
        </div>
        <div className="mt-12 flex items-start gap-4 border-t border-border pt-7">
          <LockKeyhole size={19} className="mt-0.5 shrink-0 text-primary" />
          <div>
            <h3 className="text-sm font-medium">{t("privacy")}</h3>
            <p className="mt-2 max-w-3xl text-sm leading-relaxed text-muted-foreground">
              {t("privacyBody")}
            </p>
            <a
              href="#docs/privacy"
              className="mt-3 inline-flex items-center gap-1 text-xs font-medium text-primary hover:underline"
            >
              {t("security")}
              <ArrowRight size={13} />
            </a>
          </div>
        </div>
      </div>
    </section>
  )
}

function Faq() {
  const t = useTranslations("faq")
  return (
    <section className="mx-auto grid max-w-7xl gap-8 px-6 py-20 md:grid-cols-3 lg:px-12 lg:py-24">
      <h2>{t("title")}</h2>
      <div className="md:col-span-2">
        {(["price", "offline", "ai", "files"] as const).map((key) => (
          <details key={key} className="group border-b border-border py-5 first:border-t">
            <summary className="cursor-pointer text-sm font-medium">{t(`${key}Q`)}</summary>
            <p className="mt-4 max-w-2xl text-sm leading-relaxed text-muted-foreground">
              {t(`${key}A`)}
            </p>
          </details>
        ))}
      </div>
    </section>
  )
}

function ClosingAction() {
  const t = useTranslations("closing")
  return (
    <section className="studio">
      <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-6 px-6 py-14 lg:px-12 lg:py-20">
        <h2>{t("title")}</h2>
        <Button asChild className="h-12 rounded-md px-5 font-semibold">
          <a href={editorUrl}>
            {t("action")}
            <ArrowUpRight />
          </a>
        </Button>
      </div>
    </section>
  )
}

function Article({ article }: { article: (typeof articles)[number] }) {
  const t = useTranslations()
  const { id, reference } = article
  return (
    <div className="mx-auto grid max-w-7xl gap-10 px-6 py-12 md:grid-cols-4 lg:gap-16 lg:px-12 lg:py-16">
      <aside>
        <a
          href="#documentation"
          className="mb-8 inline-flex items-center gap-2 text-xs text-muted-foreground hover:text-primary"
        >
          <ArrowLeft size={14} />
          {t("docs.back")}
        </a>
        <nav aria-label={t("docs.navigation")} className="flex flex-wrap gap-1 md:flex-col">
          {articles.map((item) => (
            <a
              key={item.id}
              href={`#docs/${item.id}`}
              aria-current={item.id === id ? "page" : undefined}
              className={cn(
                "rounded-lg px-3 py-3 text-sm transition-colors hover:bg-muted",
                item.id === id ? "bg-primary/10 font-medium text-primary" : "text-muted-foreground",
              )}
            >
              {t(`articles.${item.id}.title`)}
            </a>
          ))}
        </nav>
      </aside>
      <article className="min-w-0 md:col-span-3">
        <Eyebrow>{t(`articles.${id}.category`)}</Eyebrow>
        <h1
          id={`docs/${id}`}
          tabIndex={-1}
          className="scroll-mt-24 text-4xl font-medium leading-tight tracking-tight outline-none sm:text-5xl"
        >
          {t(`articles.${id}.title`)}
        </h1>
        <p className="mt-6 max-w-2xl text-lg leading-relaxed text-muted-foreground">
          {t(`articles.${id}.intro`)}
        </p>
        <div className="my-10 max-w-2xl space-y-9">
          {(["one", "two", "three"] as const).map((key) => (
            <section key={key}>
              <h2 className="mb-3 text-xl font-medium tracking-tight">
                {t(`articles.${id}.${key}Title`)}
              </h2>
              <p className="text-base leading-relaxed text-muted-foreground">
                {t(`articles.${id}.${key}`)}
              </p>
              {id === "local-installation" && key === "one" && (
                <pre className="mt-5 overflow-x-auto rounded-xl border border-border bg-panel p-5 text-xs leading-loose">
                  <code>{`git clone ${repository}.git\ncd VibeShape\nbun install\nbun run dev`}</code>
                </pre>
              )}
            </section>
          ))}
        </div>
        <ActionLink href={referenceUrl(reference)} secondary>
          {t("docs.canonical")}
          <ArrowUpRight size={16} />
        </ActionLink>
        <p className="mt-6 max-w-2xl border-t border-border pt-6 text-xs leading-relaxed text-muted-foreground">
          {t("docs.sourceNote")}
        </p>
        <a
          href="#documentation"
          className="mt-8 inline-flex items-center gap-2 text-sm text-primary hover:underline"
        >
          {t("docs.next")}
          <ArrowRight size={15} />
        </a>
      </article>
    </div>
  )
}

function Footer() {
  const t = useTranslations("footer")
  return (
    <footer className="border-t border-border">
      <div className="mx-auto flex max-w-7xl flex-wrap justify-between gap-8 px-6 py-10 lg:px-12">
        <div>
          <a
            href="#overview"
            className="flex items-center gap-2 text-lg font-semibold tracking-tight"
          >
            <img
              src={assetUrl("brand/logo-mark.png?v=benchy-mesh")}
              alt=""
              width="25"
              height="25"
            />
            VibeShape
          </a>
          <p className="mt-3 text-xs text-muted-foreground">{t("line")}</p>
          <p className="mt-2 text-[10px] text-muted-foreground">{t("license")}</p>
        </div>
        <div className="flex flex-col items-start gap-4 text-xs text-muted-foreground sm:items-end">
          <div className="flex flex-wrap gap-6">
            <a href={repository} className="hover:text-primary">
              {t("source")}
            </a>
            <a href="#docs/privacy" className="hover:text-primary">
              {t("privacy")}
            </a>
            <a href={referenceUrl("docs/roadmap.md")} className="hover:text-primary">
              {t("roadmap")}
            </a>
          </div>
          <p>{t("made")}</p>
        </div>
      </div>
    </footer>
  )
}

export function App() {
  const t = useTranslations()
  const hash = useSyncExternalStore(subscribeToHash, getHash)
  const article = articles.find(({ id }) => hash === `#docs/${id}`)
  useEffect(() => {
    document.title = article
      ? t("metadata.articleTitle", { title: t(`articles.${article.id}.title`) })
      : t("metadata.landingTitle")
  }, [article, t])
  useEffect(() => {
    if (article || hash === "#overview") {
      window.scrollTo(0, 0)
      document.querySelector<HTMLHeadingElement>("main h1")?.focus({ preventScroll: true })
    } else if (hash) {
      focusSection(hash)
    }
  }, [article, hash])
  return (
    <>
      <Button
        onClick={() => document.getElementById("main")?.focus()}
        className="fixed left-4 top-4 z-50 -translate-y-24 rounded-lg bg-primary px-5 py-3 text-primary-foreground focus:translate-y-0"
      >
        {t("nav.skip")}
      </Button>
      <Header />
      <main id="main" tabIndex={-1} className="outline-none">
        {article ? (
          <Article article={article} />
        ) : (
          <>
            <Hero />
            <Workflow />
            <UseCases />
            <Features />
            <AgentSection />
            <Documentation />
            <Downloads />
            <Faq />
            <ClosingAction />
          </>
        )}
      </main>
      <Footer />
    </>
  )
}
