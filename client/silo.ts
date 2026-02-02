type LogLevel = "log" | "info" | "warn" | "error" | "debug";
type Source = "rn-native" | "rn-webview" | "web";

interface LogEntry {
	level: LogLevel;
	source: Source;
	message: string;
	data?: unknown;
	timestamp: string;
}

const SILO_URL = process.env.SILO_URL || "http://localhost:3033";

let buffer: LogEntry[] = [];
let flushTimeout: ReturnType<typeof setTimeout> | null = null;

const flush = async () => {
	if (buffer.length === 0) return;

	const entries = buffer;
	buffer = [];
	flushTimeout = null;

	try {
		await fetch(`${SILO_URL}/logs`, {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify(entries),
		});
	} catch {
		// silo probably not running - silently drop
	}
};

const scheduleFlush = () => {
	if (flushTimeout) return;
	flushTimeout = setTimeout(flush, 50);
};

const send = (level: LogLevel, source: Source, args: unknown[]) => {
	const message = args
		.map((a) => (typeof a === "string" ? a : JSON.stringify(a)))
		.join(" ");

	const data =
		args.length > 1 || typeof args[0] !== "string" ? args : undefined;

	buffer.push({
		level,
		source,
		message,
		data,
		timestamp: new Date().toISOString(),
	});

	scheduleFlush();
};

export const interceptConsole = (source: Source) => {
	const original = {
		log: console.log,
		info: console.info,
		warn: console.warn,
		error: console.error,
		debug: console.debug,
	};

	console.log = (...args: unknown[]) => {
		original.log(...args);
		send("log", source, args);
	};

	console.info = (...args: unknown[]) => {
		original.info(...args);
		send("info", source, args);
	};

	console.warn = (...args: unknown[]) => {
		original.warn(...args);
		send("warn", source, args);
	};

	console.error = (...args: unknown[]) => {
		original.error(...args);
		send("error", source, args);
	};

	console.debug = (...args: unknown[]) => {
		original.debug(...args);
		send("debug", source, args);
	};

	return () => {
		console.log = original.log;
		console.info = original.info;
		console.warn = original.warn;
		console.error = original.error;
		console.debug = original.debug;
	};
};

// for RN native - call in App.tsx
export const initSiloRN = () => interceptConsole("rn-native");

// for web app in webview - call in index.tsx or App.tsx
export const initSiloWebview = () => interceptConsole("rn-webview");

// for standalone web app
export const initSiloWeb = () => interceptConsole("web");
