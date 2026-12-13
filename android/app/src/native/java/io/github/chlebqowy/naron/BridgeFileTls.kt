package io.github.chlebqowy.naron

import java.net.HttpURLConnection
import java.net.Proxy
import java.net.URL
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager

internal fun openBridgeDownload(url: URL, fingerprint: String): HttpURLConnection {
    require(url.userInfo == null) { "Invalid bridge address" }
    val host = url.host.trim('[', ']')
    val loopback = host in setOf("127.0.0.1", "::1", "localhost")
    require(url.protocol == "https" || (url.protocol == "http" && loopback && fingerprint.isBlank())) {
        "Remote bridge downloads require HTTPS"
    }

    val address = if (url.protocol == "http" && host == "localhost") {
        URL("http", "127.0.0.1", url.port, url.file)
    } else url
    val connection = address.openConnection(Proxy.NO_PROXY) as HttpURLConnection
    connection.instanceFollowRedirects = false
    if (fingerprint.isBlank()) return connection

    require(connection is HttpsURLConnection && fingerprint.matches(Regex("[0-9a-fA-F]{64}"))) {
        "Invalid bridge certificate fingerprint"
    }
    val expected = fingerprint.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
    val trust = object : X509TrustManager {
        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()

        override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            throw CertificateException("Client certificates are not accepted")
        }

        override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            val cert = chain?.firstOrNull() ?: throw CertificateException("Missing bridge certificate")
            val actual = MessageDigest.getInstance("SHA-256").digest(cert.encoded)
            if (!MessageDigest.isEqual(actual, expected)) {
                throw CertificateException("The bridge certificate fingerprint changed")
            }
        }
    }
    val context = SSLContext.getInstance("TLS")
    context.init(null, arrayOf(trust), null)
    connection.sslSocketFactory = context.socketFactory
    // The certificate's pinned fingerprint is the host identity for LAN IP addresses.
    connection.hostnameVerifier = javax.net.ssl.HostnameVerifier { _, _ -> true }
    return connection
}
