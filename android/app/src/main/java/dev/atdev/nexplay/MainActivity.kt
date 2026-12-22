package dev.atdev.nexplay

import android.app.Activity
import android.os.Bundle
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.util.concurrent.Executors

class MainActivity : Activity() {
    private val executor = Executors.newSingleThreadExecutor()
    private lateinit var endpoint: EditText
    private lateinit var output: TextView
    private lateinit var healthButton: Button
    private lateinit var providersButton: Button

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(28, 36, 28, 24)
        }
        val title = TextView(this).apply {
            text = "NEXPLAY"
            textSize = 30f
            setTypeface(null, android.graphics.Typeface.BOLD)
        }
        val subtitle = TextView(this).apply {
            text = "Cloud gaming · Provider diagnostics"
            textSize = 14f
        }
        endpoint = EditText(this).apply {
            hint = "https://your-nexplay-worker.workers.dev"
            setSingleLine(true)
            inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_URI
        }
        healthButton = Button(this).apply { text = "Check gateway" }
        providersButton = Button(this).apply { text = "Discover providers" }
        output = TextView(this).apply {
            text = "Enter your NEXPLAY gateway URL to begin."
            textSize = 14f
            setTextIsSelectable(true)
        }

        root.addView(title)
        root.addView(subtitle)
        root.addView(endpoint, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = 28 })
        root.addView(healthButton)
        root.addView(providersButton)
        root.addView(output, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = 20 })

        val scroll = ScrollView(this).apply { addView(root) }
        setContentView(scroll)

        healthButton.setOnClickListener { request("/healthz") }
        providersButton.setOnClickListener { request("/api/providers") }
    }

    private fun request(path: String) {
        val base = endpoint.text.toString().trim().trimEnd('/')
        val parsed = runCatching { URI(base) }.getOrNull()
        if (parsed == null || parsed.scheme != "https" || parsed.host.isNullOrBlank()) {
            output.text = "Use a valid HTTPS gateway URL."
            return
        }

        healthButton.isEnabled = false
        providersButton.isEnabled = false
        output.text = "Connecting…"
        executor.execute {
            val result = runCatching {
                val connection = URL(base + path).openConnection() as HttpURLConnection
                try {
                    connection.requestMethod = "GET"
                    connection.connectTimeout = 8_000
                    connection.readTimeout = 8_000
                    connection.setRequestProperty("Accept", "application/json")
                    val status = connection.responseCode
                    val stream = if (status in 200..299) connection.inputStream else connection.errorStream
                    val body = stream?.bufferedReader()?.use { it.readText() }.orEmpty()
                    if (status !in 200..299) error("HTTP $status: $body")
                    val pretty = runCatching { JSONObject(body).toString(2) }.getOrDefault(body)
                    "HTTP $status\n\n$pretty"
                } finally {
                    connection.disconnect()
                }
            }.getOrElse { "Request failed: ${it.message ?: "unknown error"}" }

            runOnUiThread {
                output.text = result
                healthButton.isEnabled = true
                providersButton.isEnabled = true
            }
        }
    }

    override fun onDestroy() {
        executor.shutdownNow()
        super.onDestroy()
    }
}
