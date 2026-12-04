import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import forge from 'node-forge';

function generateIdentity() {
  const keys = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
  const key = keys.privateKey.export({ type: 'pkcs8', format: 'pem' });
  const certificate = forge.pki.createCertificate();
  certificate.publicKey = forge.pki.publicKeyFromPem(keys.publicKey.export({ type: 'spki', format: 'pem' }));
  certificate.serialNumber = '01' + crypto.randomBytes(15).toString('hex');
  certificate.validity.notBefore = new Date(Date.now() - 24 * 60 * 60 * 1000);
  certificate.validity.notAfter = new Date();
  certificate.validity.notAfter.setUTCFullYear(certificate.validity.notAfter.getUTCFullYear() + 10);
  const subject = [{ name: 'commonName', value: 'Orbit Pocket bridge' }];
  certificate.setSubject(subject);
  certificate.setIssuer(subject);
  certificate.setExtensions([
    { name: 'basicConstraints', cA: false },
    { name: 'keyUsage', digitalSignature: true, keyEncipherment: true },
    { name: 'extKeyUsage', serverAuth: true },
  ]);
  certificate.sign(forge.pki.privateKeyFromPem(key), forge.md.sha256.create());
  return { key, cert: forge.pki.certificateToPem(certificate) };
}

function localIdentity() {
  const dir = path.join(os.homedir(), '.agy-pocket');
  fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
  const file = path.join(dir, 'tls-identity.json');
  if (!fs.existsSync(file)) {
    const staging = path.join(dir, `.tls-${crypto.randomUUID()}.tmp`);
    try {
      fs.writeFileSync(staging, JSON.stringify(generateIdentity()), { flag: 'wx', mode: 0o600 });
      try {
        fs.linkSync(staging, file);
      } catch (error) {
        if (error.code !== 'EEXIST') throw error;
      }
    } finally {
      if (fs.existsSync(staging)) fs.unlinkSync(staging);
    }
  }
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

export function bridgeTlsIdentity() {
  const certFile = process.env.AGY_POCKET_TLS_CERT;
  const keyFile = process.env.AGY_POCKET_TLS_KEY;
  if (Boolean(certFile) !== Boolean(keyFile)) throw new Error('Set both AGY_POCKET_TLS_CERT and AGY_POCKET_TLS_KEY.');
  const identity = certFile
    ? { cert: fs.readFileSync(certFile), key: fs.readFileSync(keyFile) }
    : localIdentity();
  const certificate = new crypto.X509Certificate(identity.cert);
  if (!certificate.checkPrivateKey(crypto.createPrivateKey(identity.key))) {
    throw new Error('The bridge certificate does not match its private key.');
  }
  return { ...identity, fingerprint: certificate.fingerprint256.replaceAll(':', '').toLowerCase() };
}
