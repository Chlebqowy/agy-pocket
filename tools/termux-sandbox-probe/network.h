#ifndef ORBIT_NETWORK_H
#define ORBIT_NETWORK_H

/* Restrict socket creation and connection, allowing private Unix socket pairs. */
int restrict_probe_network(void);

#endif
