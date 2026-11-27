const GITHUB_URL = "https://github.com/SachPlayZ/Blight";

export default function Home() {
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-6 px-6 text-center">
      <span className="rounded-full border border-amber-300 bg-amber-50 px-3 py-1 text-xs font-medium tracking-wide text-amber-900 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300">
        Testnet build in progress
      </span>
      <h1 className="text-5xl font-semibold tracking-tight">Blight</h1>
      <p className="max-w-md text-lg leading-8 text-zinc-600 dark:text-zinc-400">
        One-transaction position management for Blend on Stellar.
      </p>
      <a
        href={GITHUB_URL}
        className="text-sm font-medium text-zinc-500 underline underline-offset-4 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100"
      >
        github.com/SachPlayZ/Blight
      </a>
    </main>
  );
}
