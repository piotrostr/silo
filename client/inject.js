// silo console forwarder - auto-detects environment
// usage: eval(await fetch('https://raw.githubusercontent.com/YOUR/silo/main/client/inject.js').then(r=>r.text()))
// or: import 'https://your-cdn.com/silo/inject.js'
((url) => {
	const isRN =
		typeof navigator !== "undefined" && navigator.product === "ReactNative";
	const isWebview =
		typeof window !== "undefined" &&
		(window.ReactNativeWebView || window.parent !== window);
	const source = isRN ? "rn-native" : isWebview ? "rn-webview" : "web";

	let buffer = [];
	let timeout = null;

	const flush = () => {
		if (!buffer.length) return;
		const entries = buffer;
		buffer = [];
		timeout = null;
		fetch(url + "/logs", {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify(entries),
		}).catch(() => {});
	};

	const send = (level, args) => {
		buffer.push({
			level,
			source,
			message: args
				.map((a) => (typeof a === "string" ? a : JSON.stringify(a)))
				.join(" "),
			data: args.length > 1 || typeof args[0] !== "string" ? args : undefined,
			timestamp: new Date().toISOString(),
		});
		if (!timeout) timeout = setTimeout(flush, 50);
	};

	["log", "info", "warn", "error", "debug"].forEach((level) => {
		const orig = console[level];
		console[level] = (...args) => {
			orig.apply(console, args);
			send(level, args);
		};
	});

	console.log("[silo] intercepting as", source);
})(typeof SILO_URL !== "undefined" ? SILO_URL : "http://localhost:3033");
